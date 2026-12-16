//! What keeps the launcher busy: the game it started, and a long job (the preparation). Each is
//! asked from the thing itself (the game's process, a guard held while the job runs), so a
//! "busy" state can never outlive the game or the job: a panic, or a game closed while its
//! waiting thread was late, cannot leave the launcher saying « close the game » for nothing.

use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Given to the game: when set, "Restart" in its pause menu exits with this code instead of
/// starting a new process itself, and the launcher starts it again ([`Game::follow`]). A process
/// started by the game itself was a stranger to the launcher: the launcher thought the game had
/// quit (its music came back) and the new process wrote no log.
pub const RESTART_ENV: &str = "NTR_RESTART_EXIT_CODE";
pub const RESTART_CODE: i32 = 75;

struct GameState {
    /// Between the check and the start (the safety copy, the log): a second start is refused.
    starting: bool,
    /// `follow()` is actively watching the session (and will handle `RESTART_CODE`).
    following: bool,
    child: Option<Child>,
    /// Exit code reaped by `running()` before `wait()` or `follow()` observed it.
    exited: Option<Option<i32>>,
}

/// The game started by the launcher.
pub struct Game {
    state: Mutex<GameState>,
    changed: Condvar,
}

/// Held while the game starts; dropped (even by a panic), the start is over.
pub struct Starting<'a> {
    game: &'a Game,
    active: bool,
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        if self.active {
            let mut s = self.game.lock();
            s.starting = false;
            self.game.changed.notify_all();
        }
    }
}

struct Following<'a>(&'a Game);

impl Drop for Following<'_> {
    fn drop(&mut self) {
        let mut s = self.0.lock();
        s.following = false;
        self.0.changed.notify_all();
    }
}

impl Game {
    pub const fn new() -> Game {
        Game {
            state: Mutex::new(GameState { starting: false, following: false, child: None, exited: None }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, GameState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Polls the tracked child under the lock; preserves its exit status instead of discarding it.
    fn poll_child_locked(s: &mut GameState, changed: &Condvar) -> bool {
        match s.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(None)) => true,
            Some(Ok(Some(status))) => {
                s.child = None;
                s.exited = Some(status.code());
                changed.notify_all();
                false
            }
            Some(Err(_)) => {
                s.child = None;
                s.exited = Some(None);
                changed.notify_all();
                false
            }
            None => false,
        }
    }

    /// The game's process is alive (or being started, or restarting inside [`Game::follow`]).
    /// If the process ended here, its exit status is preserved for [`Game::wait`] / [`Game::follow`].
    pub fn running(&self) -> bool {
        let mut s = self.lock();
        if s.starting {
            return true;
        }
        if Self::poll_child_locked(&mut s, &self.changed) {
            return true;
        }
        s.following && s.exited == Some(Some(RESTART_CODE))
    }

    /// Atomically reserves the start: `None` while a game runs, starts, or is being followed.
    pub fn reserve(&self) -> Option<Starting<'_>> {
        let mut s = self.lock();
        if s.starting || s.following || Self::poll_child_locked(&mut s, &self.changed) {
            return None;
        }
        s.exited = None;
        s.starting = true;
        Some(Starting { game: self, active: true })
    }

    /// The game started: it is followed from now on (the reservation ends atomically).
    pub fn started(&self, mut reserved: Starting<'_>, child: Child) {
        let mut s = self.lock();
        s.child = Some(child);
        s.exited = None;
        s.starting = false;
        reserved.active = false;
        self.changed.notify_all();
    }

    /// Waits under `s` until the current child exits (or returns a status already reaped by `running()`).
    fn wait_locked<'a>(&self, mut s: MutexGuard<'a, GameState>) -> (MutexGuard<'a, GameState>, Option<i32>) {
        loop {
            if let Some(code) = s.exited.take() {
                return (s, code);
            }
            match s.child.as_mut().map(|c| c.try_wait()) {
                None => return (s, None),
                Some(Ok(Some(status))) => {
                    s.child = None;
                    return (s, status.code());
                }
                Some(Err(_)) => {
                    s.child = None;
                    return (s, None);
                }
                Some(Ok(None)) => {
                    s = self.changed.wait_timeout(s, Duration::from_millis(200)).unwrap_or_else(|e| e.into_inner()).0;
                }
            }
        }
    }

    /// Follows the game until it really ends: when it exits with [`RESTART_CODE`] ("Restart"
    /// in its pause menu, see [`RESTART_ENV`]), it is started again with `spawn` and the same
    /// session goes on (music off, same log). Returns the final exit code.
    pub fn follow(&self, mut spawn: impl FnMut() -> std::io::Result<Child>) -> Option<i32> {
        {
            let mut s = self.lock();
            s.following = true;
        }
        let _following = Following(self);
        loop {
            let reserved = {
                let s = self.lock();
                let (mut s, code) = self.wait_locked(s);
                if code != Some(RESTART_CODE) {
                    return code;
                }
                // Reserve the restart atomically before releasing the lock so nothing slips between.
                s.starting = true;
                Starting { game: self, active: true }
            };
            match spawn() {
                Ok(child) => self.started(reserved, child),
                Err(e) => {
                    drop(reserved);
                    eprintln!("[game] restart launch could not start: {e}");
                    return Some(RESTART_CODE);
                }
            }
        }
    }

    /// Waits until the game ends; its exit code (none if it was killed or already forgotten).
    pub fn wait(&self) -> Option<i32> {
        let s = self.lock();
        self.wait_locked(s).1
    }
}

impl Default for Game {
    fn default() -> Self {
        Game::new()
    }
}

/// A long job that runs once at a time (preparation, Android export, update), and the request to stop it.
pub struct Job {
    busy: AtomicBool,
    pub cancel: AtomicBool,
}

/// Held while the job runs; dropped (at its end, or by a panic), the job is over.
pub struct Running<'a>(&'a Job);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::SeqCst);
        self.0.cancel.store(false, Ordering::SeqCst);
    }
}

impl Job {
    pub const fn new() -> Job {
        Job { busy: AtomicBool::new(false), cancel: AtomicBool::new(false) }
    }

    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    /// Starts the job: `None` if it is already running.
    pub fn start(&self) -> Option<Running<'_>> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return None;
        }
        self.cancel.store(false, Ordering::SeqCst);
        Some(Running(self))
    }

    /// Asks the job to stop; false when none runs (nothing to cancel).
    pub fn request_cancel(&self) -> bool {
        if !self.busy() {
            return false;
        }
        self.cancel.store(true, Ordering::SeqCst);
        true
    }

    pub fn cancelling(&self) -> bool {
        self.busy() && self.cancel.load(Ordering::SeqCst)
    }
}

impl Default for Job {
    fn default() -> Self {
        Job::new()
    }
}

/// Mutual exclusion across the launcher's exclusive operations: playing a game, preparing a game,
/// building an Android module, and updating. Every operation holds an RAII guard until it ends
/// (even on panic), and checks + acquisition happen atomically under a short-lived gate lock.
pub struct Ops {
    pub game: Game,
    pub prepare: Job,
    pub android: Job,
    pub update: Job,
    gate: Mutex<()>,
}

impl Ops {
    pub const fn new() -> Ops {
        Ops {
            game: Game::new(),
            prepare: Job::new(),
            android: Job::new(),
            update: Job::new(),
            gate: Mutex::new(()),
        }
    }

    fn gate(&self) -> MutexGuard<'_, ()> {
        self.gate.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reserves starting the game if no preparation, Android build, or update is active.
    pub fn reserve_game(&self) -> Result<Starting<'_>, &'static str> {
        let _g = self.gate();
        if self.prepare.busy() {
            return Err("prepare.wait");
        }
        if self.android.busy() {
            return Err("android.wait");
        }
        if self.update.busy() {
            return Err("updates.alreadyRunning");
        }
        self.game.reserve().ok_or("game.alreadyRunning")
    }

    /// Starts game preparation if no game, Android build, or update is active.
    pub fn start_prepare(&self) -> Result<Running<'_>, &'static str> {
        let _g = self.gate();
        if self.game.running() {
            return Err("prepare.closeGame");
        }
        if self.android.busy() {
            return Err("android.wait");
        }
        if self.update.busy() {
            return Err("updates.alreadyRunning");
        }
        self.prepare.start().ok_or("prepare.alreadyRunning")
    }

    /// Starts an Android module build if no game, preparation, or update is active.
    pub fn start_android(&self) -> Result<Running<'_>, &'static str> {
        let _g = self.gate();
        if self.game.running() {
            return Err("prepare.closeGame");
        }
        if self.prepare.busy() {
            return Err("prepare.wait");
        }
        if self.update.busy() {
            return Err("updates.alreadyRunning");
        }
        self.android.start().ok_or("android.alreadyRunning")
    }

    /// Starts a kit or launcher update if no game, preparation, or Android build is active.
    pub fn start_update(&self) -> Result<Running<'_>, &'static str> {
        let _g = self.gate();
        if self.game.running() {
            return Err("updates.closeGame");
        }
        if self.prepare.busy() {
            return Err("updates.preparing");
        }
        if self.android.busy() {
            return Err("android.wait");
        }
        self.update.start().ok_or("updates.alreadyRunning")
    }

    /// Ensures no exclusive activity is running before switching version (`game_code` error code)
    /// or scheduling a rebuild.
    pub fn check_idle(&self, game_err: &'static str, prepare_err: &'static str) -> Result<(), &'static str> {
        let _g = self.gate();
        if self.game.running() {
            return Err(game_err);
        }
        if self.prepare.busy() {
            return Err(prepare_err);
        }
        if self.android.busy() {
            return Err("android.wait");
        }
        if self.update.busy() {
            return Err("updates.alreadyRunning");
        }
        Ok(())
    }
}

impl Default for Ops {
    fn default() -> Self {
        Ops::new()
    }
}

/// Spawns a fire-and-forget desktop helper (`xdg-open`, `open`, `explorer`, `rundll32`) with the
/// host environment restored and stdio detached, reaping it on a lightweight background thread so
/// short-lived helpers never stay as zombie processes on Unix.
pub fn spawn_reaped(cmd: &mut std::process::Command) -> std::io::Result<()> {
    crate::host_env::apply(cmd);
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let _ = std::thread::Builder::new().name("reap-helper".into()).spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn sleeper(seconds: &str) -> Child {
        std::process::Command::new("sleep").arg(seconds).spawn().unwrap()
    }

    #[test]
    fn game_running_follows_the_process() {
        let game = Game::new();
        assert!(!game.running());
        let r = game.reserve().unwrap();
        // While it starts, a second start is refused, and the game counts as running.
        assert!(game.running());
        assert!(game.reserve().is_none());
        game.started(r, sleeper("0.3"));
        assert!(game.running());
        assert!(game.reserve().is_none());
        // Ended: no longer running, even if nobody waited for it.
        std::thread::sleep(Duration::from_millis(700));
        assert!(!game.running());
        assert!(game.reserve().is_some());
    }

    #[test]
    fn game_wait_returns_the_exit_code() {
        let game = Game::new();
        let r = game.reserve().unwrap();
        game.started(r, std::process::Command::new("sh").args(["-c", "exit 3"]).spawn().unwrap());
        assert_eq!(game.wait(), Some(3));
        assert!(!game.running());
    }

    #[test]
    fn running_preserves_exit_status_for_wait_and_restart() {
        // Calling `running()` after exit must preserve the exit code for `wait()`.
        let game = Game::new();
        let r = game.reserve().unwrap();
        game.started(r, std::process::Command::new("sh").args(["-c", "exit 9"]).spawn().unwrap());
        while game.running() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(game.wait(), Some(9));
        assert_eq!(game.wait(), None);

        // Calling `running()` after RESTART_CODE exit must still let `follow()` restart the game.
        let r = game.reserve().unwrap();
        let restart = format!("exit {RESTART_CODE}");
        game.started(r, std::process::Command::new("sh").args(["-c", &restart]).spawn().unwrap());
        while game.running() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut starts = 0;
        let code = game.follow(|| {
            starts += 1;
            std::process::Command::new("sh").args(["-c", "exit 6"]).spawn()
        });
        assert_eq!(starts, 1, "restart must not be lost when running() reaped the process first");
        assert_eq!(code, Some(6));

        // Concurrent `running()` polling while `follow()` is restarting must never lose RESTART_CODE.
        let shared = Arc::new(Game::new());
        let r = shared.reserve().unwrap();
        shared.started(r, std::process::Command::new("sh").args(["-c", &format!("sleep 0.05; exit {RESTART_CODE}")]).spawn().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let poller_game = Arc::clone(&shared);
        let poller_stop = Arc::clone(&stop);
        let poller = std::thread::spawn(move || {
            while !poller_stop.load(Ordering::SeqCst) {
                let _ = poller_game.running();
                std::thread::yield_now();
            }
        });
        let mut restarts = 0;
        let final_code = shared.follow(|| {
            restarts += 1;
            let script = if restarts < 3 { format!("sleep 0.05; exit {RESTART_CODE}") } else { "exit 11".into() };
            std::process::Command::new("sh").args(["-c", &script]).spawn()
        });
        stop.store(true, Ordering::SeqCst);
        poller.join().unwrap();
        assert_eq!(restarts, 3);
        assert_eq!(final_code, Some(11));
        assert!(!shared.running());
    }

    #[test]
    fn follow_starts_the_game_again_on_restart() {
        let game = Game::new();
        let r = game.reserve().unwrap();
        let restart = format!("exit {RESTART_CODE}");
        game.started(r, std::process::Command::new("sh").args(["-c", &restart]).spawn().unwrap());
        let mut starts = 0;
        let code = game.follow(|| {
            starts += 1;
            let script = if starts < 2 { restart.clone() } else { "exit 4".into() };
            std::process::Command::new("sh").args(["-c", &script]).spawn()
        });
        assert_eq!(starts, 2, "started again after each restart");
        assert_eq!(code, Some(4), "the real end is reported once");
        assert!(!game.running());
        // A restart that cannot start reports the end.
        let r = game.reserve().unwrap();
        game.started(r, std::process::Command::new("sh").args(["-c", &restart]).spawn().unwrap());
        assert_eq!(game.follow(|| Err(std::io::Error::other("gone"))), Some(RESTART_CODE));
        assert!(!game.running());
    }

    #[test]
    fn failed_start_frees_the_game() {
        let game = Game::new();
        {
            let _r = game.reserve().unwrap();
            // The start fails here (the guard is dropped without a process).
        }
        assert!(!game.running());
        // Even a panic while starting frees it.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _r = game.reserve().unwrap();
            panic!("start failed");
        }));
        assert!(result.is_err());
        assert!(!game.running());
    }

    #[test]
    fn job_once_at_a_time_and_cancel_resets() {
        let job = Job::new();
        assert!(!job.request_cancel(), "nothing to cancel");
        let running = job.start().unwrap();
        assert!(job.busy());
        assert!(job.start().is_none());
        assert!(job.request_cancel());
        assert!(job.cancelling());
        drop(running);
        assert!(!job.busy());
        assert!(!job.cancelling());
        // A new job does not inherit the old cancel request.
        let _again = job.start().unwrap();
        assert!(!job.cancel.load(Ordering::SeqCst));
    }

    #[test]
    fn ops_mutual_exclusion_and_raii_recovery() {
        let ops = Ops::new();
        // Update blocks game, prepare, android, and a second update.
        let upd = ops.start_update().unwrap();
        assert_eq!(ops.reserve_game().err(), Some("updates.alreadyRunning"));
        assert_eq!(ops.start_prepare().err(), Some("updates.alreadyRunning"));
        assert_eq!(ops.start_android().err(), Some("updates.alreadyRunning"));
        assert_eq!(ops.start_update().err(), Some("updates.alreadyRunning"));
        assert_eq!(ops.check_idle("game.alreadyRunning", "prepare.wait"), Err("updates.alreadyRunning"));
        drop(upd);

        // Prepare blocks game, android, update, and a second prepare.
        let prep = ops.start_prepare().unwrap();
        assert_eq!(ops.reserve_game().err(), Some("prepare.wait"));
        assert_eq!(ops.start_android().err(), Some("prepare.wait"));
        assert_eq!(ops.start_update().err(), Some("updates.preparing"));
        assert_eq!(ops.start_prepare().err(), Some("prepare.alreadyRunning"));
        drop(prep);

        // Android blocks game, prepare, update, and a second android build.
        let andr = ops.start_android().unwrap();
        assert_eq!(ops.reserve_game().err(), Some("android.wait"));
        assert_eq!(ops.start_prepare().err(), Some("android.wait"));
        assert_eq!(ops.start_update().err(), Some("android.wait"));
        assert_eq!(ops.start_android().err(), Some("android.alreadyRunning"));
        drop(andr);

        // Game blocks prepare, android, update, and a second game.
        let game = ops.reserve_game().unwrap();
        assert_eq!(ops.start_prepare().err(), Some("prepare.closeGame"));
        assert_eq!(ops.start_android().err(), Some("prepare.closeGame"));
        assert_eq!(ops.start_update().err(), Some("updates.closeGame"));
        assert_eq!(ops.reserve_game().err(), Some("game.alreadyRunning"));
        drop(game);

        // A panic inside an update releases the RAII guard so subsequent operations succeed.
        let pan = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = ops.start_update().unwrap();
            panic!("simulated update crash");
        }));
        assert!(pan.is_err());
        assert!(!ops.update.busy());
        assert!(ops.start_update().is_ok());
        assert!(ops.check_idle("game.alreadyRunning", "prepare.wait").is_ok());
    }

    #[test]
    fn spawn_reaped_reaps_child_and_reports_missing_program() {
        let mut ok = std::process::Command::new("true");
        assert!(spawn_reaped(&mut ok).is_ok());
        // Give the reaper thread a brief moment to collect the exited child.
        std::thread::sleep(Duration::from_millis(50));
        let mut bad = std::process::Command::new("/nonexistent/ie-recomp-helper-bin");
        assert!(spawn_reaped(&mut bad).is_err());
    }
}
