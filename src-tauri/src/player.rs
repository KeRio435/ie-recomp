//! The launcher's music on Linux, played by the launcher itself (rodio, through ALSA: PulseAudio
//! and PipeWire answer through their ALSA plugins), never by the web view. WebKitGTK plays audio
//! with GStreamer, and a system without GStreamer's audio plugins (Fedora, Arch, SteamOS with the
//! AppImage of 0.1.31) made the web process abort a few seconds after the start: a grey window.
//! On Windows the interface plays the music itself (src/lib/music.ts), as before.
//!
//! One track at a time: the WAV file music.rs decodes from the cartridge. The interface keeps the
//! queue, the loop and the volume, and asks for the position (and the end of the track) about
//! twice a second while it plays. Without an audio output, the music is silent and says why in
//! the startup log, once.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::error::{code_of, fail};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use serde::Serialize;

fn recv_output<T>(rx: &mpsc::Receiver<Result<T, String>>, timeout: Duration) -> Result<T, String> {
    rx.recv_timeout(timeout).unwrap_or_else(|_| Err(fail("player.audioTimeout").into()))
}

/// Normal silent-fallback startup log line without raw cpal/rodio `{detail}` text, so
/// RecompLauncher's Troubleshoot scanner never sees trigger words (`failed`, `error`, `not found`,
/// `missing`) during an expected headless or audio-less fallback.
fn silent_fallback_log(err: &str) -> &'static str {
    match code_of(err).as_deref() {
        Some("player.audioTimeout") => "music: no audio output, the launcher's music is silent (output did not answer in time)",
        _ => "music: no audio output, the launcher's music is silent (default device unavailable)",
    }
}

/// The audio output: its handle, kept by a thread that owns the stream for the launcher's
/// lifetime (rodio's stream cannot move between threads). `Err`: no output (said once).
fn output() -> &'static Result<OutputStreamHandle, String> {
    static OUT: OnceLock<Result<OutputStreamHandle, String>> = OnceLock::new();
    OUT.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("music".into()).spawn(move || match OutputStream::try_default() {
            Ok((stream, handle)) => {
                let _ = tx.send(Ok(handle));
                // The stream plays as long as it lives.
                let _keep = stream;
                loop {
                    std::thread::park();
                }
            }
            Err(e) => {
                let _ = tx.send(Err(fail("player.audioOpenFailed").detail(e).into()));
            }
        });
        let got = match spawned {
            Ok(_) => recv_output(&rx, Duration::from_secs(10)),
            Err(e) => Err(fail("player.audioOpenFailed").detail(e).into()),
        };
        if let Err(e) = &got {
            crate::paths::startup_log(&crate::dirs(), silent_fallback_log(e));
        }
        got
    })
}

/// The track being played. Held behind an `Arc` so status/control operations never block behind
/// slow ALSA output initialization, disk I/O, or seek operations.
struct Playing {
    id: String,
    wav: PathBuf,
    sink: Sink,
    want_playing: AtomicBool,
    requeue: Mutex<()>,
}

/// Isolated player state (instantiated once globally via [`core`], and directly in unit tests).
struct Core {
    state: Mutex<Option<Arc<Playing>>>,
    load_gen: AtomicU64,
}

impl Core {
    fn new() -> Self {
        Self { state: Mutex::new(None), load_gen: AtomicU64::new(0) }
    }

    fn current(&self) -> Option<Arc<Playing>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn load_with<F>(&self, id: &str, wav: &Path, volume: f32, make_sink: F) -> Result<(), String>
    where
        F: FnOnce() -> Result<Sink, String>,
    {
        let prev = {
            let mut slot = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if slot.as_ref().is_some_and(|p| p.id == id && p.wav == wav && !p.sink.empty()) {
                return Ok(());
            }
            slot.take()
        };
        // Drop the previous sink outside the state mutex.
        drop(prev);

        let gen = self.load_gen.fetch_add(1, Ordering::SeqCst) + 1;

        // Perform all potentially blocking ALSA / disk / decoder work without holding `self.state`.
        let file = std::fs::File::open(wav).map_err(|e| String::from(fail("fs.readFailed").with("path", wav.display()).detail(e)))?;
        let source = Decoder::new_wav(BufReader::new(file)).map_err(|e| String::from(fail("player.decodeFailed").detail(e)))?;
        let sink = make_sink()?;
        sink.pause();
        sink.set_volume(volume.clamp(0.0, 1.0));
        sink.append(source);
        let next = Arc::new(Playing {
            id: id.to_string(),
            wav: wav.to_path_buf(),
            sink,
            want_playing: AtomicBool::new(false),
            requeue: Mutex::new(()),
        });

        let superseded = {
            let mut slot = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if self.load_gen.load(Ordering::SeqCst) != gen {
                Some(next)
            } else {
                slot.replace(next)
            }
        };
        drop(superseded);
        Ok(())
    }

    fn set_playing(&self, on: bool) {
        if let Some(cur) = self.current() {
            cur.want_playing.store(on, Ordering::SeqCst);
            if on {
                cur.sink.play();
            } else {
                cur.sink.pause();
            }
        }
    }

    fn set_volume(&self, volume: f32) {
        if let Some(cur) = self.current() {
            cur.sink.set_volume(volume.clamp(0.0, 1.0));
        }
    }

    fn seek(&self, seconds: f64) {
        let Some(cur) = self.current() else { return };
        let secs = if seconds.is_finite() && seconds > 0.0 { seconds } else { 0.0 };
        let target = Duration::from_secs_f64(secs);
        if !cur.sink.empty() {
            let res = cur.sink.try_seek(target);
            if res.is_ok() && !cur.sink.empty() {
                return;
            }
        }
        // The track has reached the end (or finished while trying to seek): re-open its WAV file
        // and re-queue it onto the sink outside `self.state` so playback does not stay stuck.
        let Ok(file) = std::fs::File::open(&cur.wav) else { return };
        let Ok(source) = Decoder::new_wav(BufReader::new(file)) else { return };
        let _requeue = cur.requeue.lock().unwrap_or_else(|e| e.into_inner());
        if !self.current().is_some_and(|active| Arc::ptr_eq(&active, &cur)) {
            return;
        }
        if !cur.sink.empty() {
            let _ = cur.sink.try_seek(target);
            return;
        }
        cur.sink.pause();
        cur.sink.append(source);
        let _ = cur.sink.try_seek(target);
        if cur.want_playing.load(Ordering::SeqCst) {
            cur.sink.play();
        }
    }

    fn loaded(&self) -> Option<String> {
        self.current().map(|p| p.id.clone())
    }

    fn status(&self) -> Status {
        match self.current() {
            Some(p) => Status { time: p.sink.get_pos().as_secs_f64(), ended: p.sink.empty() },
            None => Status { time: 0.0, ended: false },
        }
    }
}

fn core() -> &'static Core {
    static CORE: OnceLock<Core> = OnceLock::new();
    CORE.get_or_init(Core::new)
}

/// Where the track is: seconds in, and whether it ended.
#[derive(Serialize, Debug, PartialEq)]
pub struct Status {
    pub time: f64,
    pub ended: bool,
}

/// Loads the track `id` from its WAV file (paused, at `volume`): the one already loaded stays as
/// it is (the interface reloaded).
pub fn load(id: &str, wav: &Path, volume: f32) -> Result<(), String> {
    core().load_with(id, wav, volume, || {
        let handle = output().as_ref().map_err(|e| e.clone())?;
        Sink::try_new(handle).map_err(|e| fail("player.audioOpenFailed").detail(e).into())
    })
}

/// Plays (`true`) or pauses the track loaded.
pub fn set_playing(on: bool) {
    core().set_playing(on);
}

pub fn set_volume(volume: f32) {
    core().set_volume(volume);
}

/// To `seconds` into the track; a track that ended re-queues cleanly instead of staying finished.
pub fn seek(seconds: f64) {
    core().seek(seconds);
}

/// The track's id loaded, if any (the interface's `loaded`).
pub fn loaded() -> Option<String> {
    core().loaded()
}

pub fn status() -> Status {
    core().status()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_test_wav(path: &Path, rate: u32, millis: u32) {
        let frames = (rate as u64 * millis as u64 / 1000) as usize;
        let pcm = crate::music::Pcm { channels: 2, rate, samples: vec![0i16; frames * 2] };
        std::fs::write(path, crate::music::wav(&pcm)).unwrap();
    }

    fn spawn_idle_mixer(queue_rx: rodio::queue::SourcesQueueOutput<f32>) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let mut n = 0usize;
            for _sample in queue_rx {
                n += 1;
                if n.is_multiple_of(2048) {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        })
    }

    #[test]
    fn seek_at_end_of_track_requeues_cleanly() {
        let wav = std::env::temp_dir().join(format!("ie-player-seek-{}.wav", std::process::id()));
        // 1 second stereo WAV at 32728 Hz.
        write_test_wav(&wav, 32728, 1000);

        let player = Core::new();
        let (sink, queue_rx) = Sink::new_idle();
        let mixer = spawn_idle_mixer(queue_rx);

        player.load_with("TITLE", &wav, 0.5, || Ok(sink)).unwrap();
        assert_eq!(player.loaded().as_deref(), Some("TITLE"));
        assert!(!player.status().ended);

        // Play all the way until the track finishes.
        player.set_playing(true);
        let start = std::time::Instant::now();
        while !player.status().ended {
            assert!(start.elapsed() < Duration::from_secs(5), "track did not finish in time");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(player.status().ended);

        // Pause at the end and seek back to 0.4 s: must re-queue cleanly, not stay ended, and
        // preserve the paused state with the requested position.
        player.set_playing(false);
        player.seek(0.4);
        let st = player.status();
        assert!(!st.ended, "seek after track end must re-queue instead of staying ended");
        assert!((st.time - 0.4).abs() < 0.05, "expected seek position ~0.4 s, got {:?}", st);

        // Resume to let it finish a second time, then seek to 0.0 while playing: must re-queue
        // and resume playback cleanly (also verify NaN/negative values clamp safely to 0.0).
        player.set_playing(true);
        let start = std::time::Instant::now();
        while !player.status().ended {
            assert!(start.elapsed() < Duration::from_secs(5), "re-queued track did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        player.set_playing(false);
        player.seek(f64::NAN);
        let st = player.status();
        assert!(!st.ended && st.time < 0.05, "NaN seek should clamp to 0.0 and re-queue: {st:?}");

        drop(player);
        mixer.join().unwrap();
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn status_does_not_block_during_slow_output_init() {
        let wav = std::env::temp_dir().join(format!("ie-player-nonblock-{}.wav", std::process::id()));
        write_test_wav(&wav, 32728, 200);

        let player = Arc::new(Core::new());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let p_load = Arc::clone(&player);
        let wav_load = wav.clone();

        let (sink, queue_rx) = Sink::new_idle();
        let mixer = spawn_idle_mixer(queue_rx);

        let loader = std::thread::spawn(move || {
            p_load
                .load_with("TITLE", &wav_load, 0.35, move || {
                    let _ = entered_tx.send(());
                    let _ = release_rx.recv();
                    Ok(sink)
                })
                .unwrap();
        });

        // Wait until the loader is blocked inside output/sink creation.
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        // Status and controls must return immediately without waiting on the blocked sink init.
        let t0 = std::time::Instant::now();
        let st = player.status();
        player.set_volume(0.8);
        player.set_playing(false);
        assert!(t0.elapsed() < Duration::from_millis(200), "status/controls stalled for {:?}", t0.elapsed());
        assert_eq!(st, Status { time: 0.0, ended: false });

        let _ = release_tx.send(());
        loader.join().unwrap();
        assert_eq!(player.loaded().as_deref(), Some("TITLE"));

        drop(player);
        mixer.join().unwrap();
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn structured_error_codes_for_timeout_and_bad_tracks() {
        use crate::error::code_of;

        let (_tx, rx) = mpsc::channel::<Result<(), String>>();
        let timeout_err = recv_output(&rx, Duration::from_millis(5)).unwrap_err();
        assert_eq!(code_of(&timeout_err).as_deref(), Some("player.audioTimeout"));

        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        tx.send(Err(fail("player.audioOpenFailed").detail("no device").into())).unwrap();
        let open_err = recv_output(&rx, Duration::from_millis(50)).unwrap_err();
        assert_eq!(code_of(&open_err).as_deref(), Some("player.audioOpenFailed"));

        let player = Core::new();
        let nonexistent = std::env::temp_dir().join(format!("ie-player-absent-{}.wav", std::process::id()));
        let _ = std::fs::remove_file(&nonexistent);
        let read_err = player.load_with("TITLE", &nonexistent, 0.5, || Ok(Sink::new_idle().0)).unwrap_err();
        assert_eq!(code_of(&read_err).as_deref(), Some("fs.readFailed"));

        let bad_wav = std::env::temp_dir().join(format!("ie-player-bad-{}.wav", std::process::id()));
        std::fs::write(&bad_wav, b"not a wav file").unwrap();
        let decode_err = player.load_with("TITLE", &bad_wav, 0.5, || Ok(Sink::new_idle().0)).unwrap_err();
        assert_eq!(code_of(&decode_err).as_deref(), Some("player.decodeFailed"));
        let _ = std::fs::remove_file(&bad_wav);
    }

    #[test]
    fn silent_fallback_log_omits_raw_detail_and_trigger_words() {
        let open_err: String = fail("player.audioOpenFailed")
            .detail("ALSA function 'snd_pcm_open' failed with error: device not found (missing plugin)")
            .into();
        let timeout_err: String = fail("player.audioTimeout").into();

        for line in [silent_fallback_log(&open_err), silent_fallback_log(&timeout_err), silent_fallback_log("raw error failed not found missing")] {
            let lower = line.to_ascii_lowercase();
            assert!(lower.contains("silent"), "expected silent fallback note, got {line:?}");
            for word in ["failed", "error", "not found", "missing"] {
                assert!(!lower.contains(word), "fallback startup log must not contain trigger word {word:?}: {line:?}");
            }
        }
        assert_ne!(silent_fallback_log(&open_err), silent_fallback_log(&timeout_err));
    }
}
