//! Discord Rich Presence while the launcher is open: "Playing Inazuma Eleven Recomp", "In the
//! launcher", with the launcher's logo. When the game starts, the launcher lets go (it closes
//! its connection, which clears its presence) and the game shows its own, with the chapter and
//! the team's level; when the game exits, the launcher's comes back.
//!
//! Nothing goes over the network: it talks to the Discord app on this PC through its local IPC
//! (a named pipe \\.\pipe\discord-ipc-N on Windows, a socket discord-ipc-N in the runtime
//! directory elsewhere), the protocol of the engine's runtime/src/discord.cpp. A message is a
//! little-endian header (opcode, length) and that many bytes of JSON: 0 HANDSHAKE, 1 FRAME.
//! Without Discord open, it tries again now and then. Always on, like the game's: an older
//! file's `ui.discord_presence` is no longer read.
//!
//! The presence has a party (the player alone, out of PARTY_MAX) and two buttons, labelled in the
//! player's language: the community server and the latest release page. Discord refuses custom
//! buttons next to a join secret ("secrets cannot currently be sent with buttons"), so the
//! launcher has the buttons and the game has "Ask to Join" / "Invite to play" (its own
//! discord.cpp), where multiplayer will be. The launcher still registers itself under
//! discord-<APP_ID>: a friend's "Join" on the game's presence opens it (event `discord-join`).

use std::io::{Read, Write};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// The "Inazuma Eleven Recomp" application in the Discord Developer Portal: its name follows
/// "Playing" on the profile. The same one as the game's (config/ie2fr/dumps.json of the engine).
const APP_ID: &str = "1579259552942260304";
/// The big picture: the launcher's logo, from this public repository.
/// The community server: the presence's first button, also opened from the launcher (`open_link`).
pub const INVITE: &str = "https://discord.gg/wWQhqh8KJU";
/// The latest release page, the presence's second button (not the .exe itself: Discord flags a
/// direct download as dangerous).
pub const DOWNLOAD: &str = "https://github.com/NassCT/ie-recomp/releases/latest";
pub const LOGO: &str = "https://raw.githubusercontent.com/NassCT/ie-recomp/main/assets/discord/logo.png";
const RETRY: Duration = Duration::from_secs(20);
const TICK: Duration = Duration::from_secs(1);
/// The size of the party shown next to the player (the player is alone in it).
pub const PARTY_MAX: u32 = 4;

/// What the interface gives, in the player's language.
#[derive(Clone, Default, PartialEq)]
pub struct Text {
    /// "In the launcher".
    pub details: String,
    /// The version shown ("Inazuma Eleven 2 - Tempête de Glace"), empty if unknown.
    pub game: String,
    /// The labels of the buttons to INVITE and DOWNLOAD.
    pub buttons: [String; 2],
}

enum Msg {
    Text(Text),
    GameRunning(bool),
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();

fn send(msg: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().map(|tx| tx.send(msg));
    }
}

pub fn set_text(text: Text) {
    send(Msg::Text(text));
}
pub fn set_game_running(on: bool) {
    send(Msg::GameRunning(on));
}

/// Starts the presence thread; `on_join` runs when a friend clicked "Join" on this player's
/// presence.
pub fn start(on_join: impl Fn() + Send + 'static) {
    let (tx, rx) = channel();
    if TX.set(Mutex::new(tx)).is_err() {
        return;
    }
    std::thread::spawn(move || {
        register();
        let started = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let party = format!("ier-{}-{started}-party", std::process::id());
        let (mut text, mut game) = (Text::default(), false);
        let mut conn: Option<Conn> = None;
        let mut sent = Text::default();
        let mut last_try: Option<Instant> = None;
        loop {
            let wanted = !game && !text.details.is_empty();
            if !wanted {
                conn = None; // closing clears the presence
                sent = Default::default();
            } else {
                if conn.is_none() && last_try.map_or(true, |t| t.elapsed() >= RETRY) {
                    last_try = Some(Instant::now());
                    conn = Conn::open();
                    sent = Default::default();
                }
                if let Some(c) = &mut conn {
                    let mut ok = true;
                    if sent != text {
                        ok = c.set_activity(&activity(&text, started, &party)).is_ok();
                        if ok {
                            sent = text.clone();
                        }
                    }
                    // Discord's answers and events: a friend clicked "Join".
                    while ok {
                        match c.pending() {
                            Some(true) => match c.read() {
                                Some((_, body)) if body["evt"] == "ACTIVITY_JOIN" => on_join(),
                                Some(_) => {}
                                None => ok = false,
                            },
                            Some(false) => break,
                            None => ok = false,
                        }
                    }
                    if !ok {
                        conn = None;
                    }
                }
            }
            match rx.recv_timeout(TICK) {
                Ok(Msg::Text(t)) => text = t,
                Ok(Msg::GameRunning(b)) => game = b,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
}

#[cfg(any(windows, test))]
fn protocol_command(exe: &std::path::Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

/// Tells Discord how to open the launcher when a friend clicks "Join" (Windows: the URL
/// protocol discord-<APP_ID> of the current user, as the official SDK's Register does).
fn register() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let Ok(exe) = std::env::current_exe() else { return };
        let key = format!(r"HKCU\Software\Classes\discord-{APP_ID}");
        let command = protocol_command(&exe);
        let entries: [(String, &str, String); 4] = [
            (key.clone(), "", format!("URL:Run game {APP_ID} protocol")),
            (key.clone(), "URL Protocol", String::new()),
            (format!(r"{key}\DefaultIcon"), "", exe.display().to_string()),
            (format!(r"{key}\shell\open\command"), "", command),
        ];
        for (k, name, value) in entries {
            let mut cmd = std::process::Command::new("reg");
            cmd.args(["add", &k, "/f", "/d", &value]);
            if name.is_empty() {
                cmd.arg("/ve");
            } else {
                cmd.args(["/v", name]);
            }
            let _ = cmd.creation_flags(0x0800_0000).output(); // CREATE_NO_WINDOW
        }
    }
}

/// `text.game`: the version shown in the launcher (cartridge.rs), as the presence's second line.
/// No join secret: Discord refuses it next to the buttons (the game's presence has it).
pub fn activity(text: &Text, started: u64, party: &str) -> Value {
    let mut a = json!({
        "details": text.details,
        "timestamps": { "start": started },
        "assets": { "large_image": LOGO, "large_text": "IE Recomp" },
        "party": { "id": party, "size": [1, PARTY_MAX] },
    });
    if !text.game.is_empty() {
        a["state"] = json!(text.game);
    }
    // Discord allows 1 to 32 characters per label; an empty label drops its button.
    let buttons: Vec<Value> = text
        .buttons
        .iter()
        .zip([INVITE, DOWNLOAD])
        .filter(|(label, _)| !label.trim().is_empty())
        .map(|(label, url)| json!({ "label": label.chars().take(32).collect::<String>(), "url": url }))
        .collect();
    if !buttons.is_empty() {
        a["buttons"] = json!(buttons);
    }
    a
}

/// One message of the IPC: header (opcode, length), then the JSON.
pub fn frame(op: u32, body: &Value) -> Vec<u8> {
    let text = body.to_string();
    let mut out = Vec::with_capacity(8 + text.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    out
}

/// The folders where Discord's socket may be, in order, without repeats (`/tmp` last).
#[cfg(unix)]
fn socket_dirs(var: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    for v in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        let Some(d) = var(v).filter(|s| !s.is_empty()) else { continue };
        let d = if d.len() > 1 { d.trim_end_matches('/').to_string() } else { d };
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    if !dirs.iter().any(|d| d == "/tmp") {
        dirs.push("/tmp".into());
    }
    dirs
}

#[cfg(windows)]
type Stream = std::fs::File;
#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;

struct Conn {
    stream: Stream,
    nonce: u64,
    /// A byte already read by `pending` (Unix), the start of the next message.
    peeked: Option<u8>,
}

impl Conn {
    #[cfg(windows)]
    fn connect() -> Option<Stream> {
        (0..10).find_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok())
    }

    /// Discord's socket: in the runtime folder (`XDG_RUNTIME_DIR` on Linux, the per-user
    /// `TMPDIR` on macOS) or a Flatpak/Snap subfolder of it. Every candidate folder is tried, so
    /// a Mac with `XDG_RUNTIME_DIR` set by some tool still finds it in `TMPDIR`.
    #[cfg(unix)]
    fn connect() -> Option<Stream> {
        for base in socket_dirs(|v| std::env::var(v).ok()) {
            for sub in ["", "app/com.discordapp.Discord/", "snap.discord/", ".flatpak/com.discordapp.Discord/xdg-run/"] {
                for i in 0..10 {
                    if let Ok(s) = Stream::connect(format!("{base}/{sub}discord-ipc-{i}")) {
                        return Some(s);
                    }
                }
            }
        }
        None
    }

    fn open() -> Option<Conn> {
        let stream = Self::connect()?;
        let mut c = Conn { stream, nonce: 0, peeked: None };
        c.stream.write_all(&frame(0, &json!({ "v": 1, "client_id": APP_ID }))).ok()?;
        let (op, body) = c.read()?;
        if op != 1 || body["evt"] != "READY" {
            return None;
        }
        c.command(json!({ "cmd": "SUBSCRIBE", "evt": "ACTIVITY_JOIN" })).ok()?;
        Some(c)
    }

    /// A message waiting: Some(true); none: Some(false); the connection broke: None.
    #[cfg(unix)]
    fn pending(&mut self) -> Option<bool> {
        if self.peeked.is_some() {
            return Some(true);
        }
        self.stream.set_nonblocking(true).ok()?;
        let mut b = [0u8; 1];
        let r = self.stream.read(&mut b);
        self.stream.set_nonblocking(false).ok()?;
        match r {
            Ok(0) => None,
            Ok(_) => {
                self.peeked = Some(b[0]);
                Some(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Some(false),
            Err(_) => None,
        }
    }

    #[cfg(windows)]
    fn pending(&mut self) -> Option<bool> {
        use std::os::windows::io::AsRawHandle;
        let mut avail = 0u32;
        let ok = unsafe {
            windows_sys::Win32::System::Pipes::PeekNamedPipe(
                self.stream.as_raw_handle() as _,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut avail,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(avail > 0)
    }

    fn command(&mut self, mut cmd: Value) -> Result<(), ()> {
        self.nonce += 1;
        cmd["nonce"] = Value::String(self.nonce.to_string());
        self.stream.write_all(&frame(1, &cmd)).map_err(|_| ())
    }

    fn read(&mut self) -> Option<(u32, Value)> {
        let mut head = [0u8; 8];
        match self.peeked.take() {
            Some(b) => {
                head[0] = b;
                self.stream.read_exact(&mut head[1..]).ok()?;
            }
            None => self.stream.read_exact(&mut head).ok()?,
        }
        let op = u32::from_le_bytes(head[0..4].try_into().ok()?);
        let len = u32::from_le_bytes(head[4..8].try_into().ok()?) as usize;
        if len > 64 * 1024 {
            return None;
        }
        let mut body = vec![0u8; len];
        self.stream.read_exact(&mut body).ok()?;
        Some((op, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    /// Discord's answer comes later, read with the events (`pending`).
    fn set_activity(&mut self, act: &Value) -> Result<(), ()> {
        self.command(json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": act } }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_has_header_then_json() {
        let f = frame(1, &json!({ "a": 1 }));
        assert_eq!(&f[0..4], &1u32.to_le_bytes());
        assert_eq!(u32::from_le_bytes(f[4..8].try_into().unwrap()) as usize, f.len() - 8);
        assert_eq!(&f[8..], br#"{"a":1}"#);
    }

    /// Every folder is a candidate: macOS's per-user TMPDIR is still tried when XDG_RUNTIME_DIR
    /// is set; no repeats, /tmp last.
    #[cfg(unix)]
    #[test]
    fn socket_dirs_in_order() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |v: &str| pairs.iter().find(|p| p.0 == v).map(|p| p.1.to_string());
        assert_eq!(socket_dirs(env(&[("XDG_RUNTIME_DIR", "/run/user/1000")])), ["/run/user/1000", "/tmp"]);
        assert_eq!(socket_dirs(env(&[("XDG_RUNTIME_DIR", "/run/user/501"), ("TMPDIR", "/var/folders/ab/T/")])), ["/run/user/501", "/var/folders/ab/T", "/tmp"]);
        assert_eq!(socket_dirs(env(&[("TMPDIR", "/tmp/"), ("TMP", "")])), ["/tmp"]);
        assert_eq!(socket_dirs(env(&[])), ["/tmp"]);
    }

    /// A fake Discord on a socket: the handshake with our application, the subscription to
    /// "Join", SET_ACTIVITY with a party, then a friend's click.
    #[cfg(unix)]
    #[test]
    fn talks_to_discord() {
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("ie-discord-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("discord-ipc-0");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let mut c = Conn { stream: s, nonce: 0, peeked: None };
            let (op, hello) = c.read().unwrap();
            assert_eq!((op, hello["client_id"].as_str()), (0, Some(APP_ID)));
            c.stream.write_all(&frame(1, &json!({ "cmd": "DISPATCH", "evt": "READY" }))).unwrap();
            let (_, sub) = c.read().unwrap();
            let (op, cmd) = c.read().unwrap();
            c.stream.write_all(&frame(1, &json!({ "cmd": "DISPATCH", "evt": "ACTIVITY_JOIN", "data": { "secret": "x" } }))).unwrap();
            (sub, op, cmd)
        });
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        let mut conn = Conn::open().expect("handshake");
        conn.set_activity(&activity(&text("Dans le launcher", "Inazuma Eleven 2 - Tempête de Glace"), 7, "p")).expect("activity");
        let (sub, op, cmd) = server.join().unwrap();
        assert_eq!((sub["cmd"].as_str(), sub["evt"].as_str()), (Some("SUBSCRIBE"), Some("ACTIVITY_JOIN")));
        assert_eq!(op, 1);
        assert_eq!(cmd["cmd"], "SET_ACTIVITY");
        assert_eq!(cmd["args"]["activity"]["details"], "Dans le launcher");
        assert_eq!(cmd["args"]["activity"]["buttons"][0]["url"], INVITE);
        assert_eq!(conn.pending(), Some(true));
        assert_eq!(conn.read().unwrap().1["evt"], "ACTIVITY_JOIN");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn text(details: &str, game: &str) -> Text {
        Text { details: details.into(), game: game.into(), buttons: ["Discord".into(), "Obtenir IE Recomp".into()] }
    }

    #[test]
    fn activity_shows_the_logo() {
        let a = activity(&text("In the launcher", ""), 5, "p");
        assert!(a.get("state").is_none());
        let ice = activity(&text("In the launcher", "Inazuma Eleven 2 - Tempête de Glace"), 5, "p");
        assert_eq!(ice["state"], "Inazuma Eleven 2 - Tempête de Glace");
        assert_eq!(a["party"]["size"], json!([1, PARTY_MAX]));
        assert_eq!(a["details"], "In the launcher");
        assert_eq!(a["assets"]["large_image"], LOGO);
        assert_eq!(a["timestamps"]["start"], 5);
        assert_eq!(a["party"]["id"], "p");
        assert!(a.get("secrets").is_none(), "Discord refuses buttons next to a join secret");
        assert_eq!(a["buttons"][0], json!({ "label": "Discord", "url": INVITE }));
        assert_eq!(a["buttons"][1], json!({ "label": "Obtenir IE Recomp", "url": DOWNLOAD }));
        assert!(!DOWNLOAD.ends_with(".exe"), "Discord flags a direct .exe link as dangerous");
    }

    #[test]
    fn buttons_are_cut_and_skipped() {
        let mut t = text("In the launcher", "");
        t.buttons = ["A label far longer than the thirty-two characters".into(), " ".into()];
        let a = activity(&t, 5, "p");
        let buttons = a["buttons"].as_array().unwrap();
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0]["label"].as_str().unwrap().chars().count(), 32);
        t.buttons = Default::default();
        assert!(activity(&t, 5, "p").get("buttons").is_none());
    }

    #[test]
    fn protocol_command_quotes_arg() {
        let cmd = protocol_command(std::path::Path::new(r"C:\Program Files\IE Recomp\IE-Recomp.exe"));
        assert_eq!(cmd, "\"C:\\Program Files\\IE Recomp\\IE-Recomp.exe\" \"%1\"");
    }
}
