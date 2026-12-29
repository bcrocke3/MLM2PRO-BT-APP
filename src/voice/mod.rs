//! Spoken shot stats: once the ball has stopped, the key numbers are said
//! out loud, and a reminder plays when the unit is not armed.
//!
//! - [`settings`]: the `Voice` section of `Settings.json`.
//! - [`phrases`]: the words (pure).
//! - [`coordinator`]: when to speak (pure; injected clock).
//! - [`engine`]: the computer's own speech (offline, default speaker).
//! - [`ogs`]: OpenGolfSim's results, so a shot is read when its ball stops,
//!   with the distances on the simulator's screen.
//!
//! The [`Voice`] handle lives in the [`SharedContext`]. Until [`start`] has
//! run it swallows everything, so tests and headless runs never speak.

pub mod coordinator;
pub mod engine;
pub mod ogs;
pub mod phrases;
pub mod settings;

use crate::launch_monitor::MonitorLinkState;
use crate::measurement::ShotRecord;
use crate::state::{SharedContext, SimulatorPhase};
use coordinator::{Action, Coordinator, Snapshot};
use phrases::{ShotNumbers, SimResult};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the voice looks at the app: the delay of "off" taking effect
/// mid-sentence, and the grain of the reminder's wait.
const TICK: Duration = Duration::from_millis(100);
/// How often the sound check behind the Settings message runs.
const PROBLEM_CHECK: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Shot(ShotNumbers),
    NotRead,
    Result(SimResult),
    Test,
}

#[derive(Default)]
struct Inner {
    tx: Mutex<Option<Sender<Event>>>,
    results_live: AtomicBool,
    voices: Mutex<Vec<String>>,
    problem: Mutex<Option<String>>,
}

/// The app's side of the voice: cheap to clone, safe from any thread.
#[derive(Clone, Default)]
pub struct Voice {
    inner: Arc<Inner>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Voice {
    fn send(&self, event: Event) {
        if let Some(tx) = lock(&self.inner.tx).as_ref() {
            let _ = tx.send(event);
        }
    }

    /// A new shot was recorded. Only ever called for live shots: opening
    /// the app or a stored session never comes through here.
    pub fn shot_recorded(&self, shot: &ShotRecord) {
        if shot.ball_speed.is_finite() && shot.ball_speed > 0.0 {
            self.send(Event::Shot(ShotNumbers::from_record(shot)));
        } else {
            self.send(Event::NotRead);
        }
    }

    /// A swing the launch monitor saw and could not measure.
    pub fn shot_not_read(&self) {
        self.send(Event::NotRead);
    }

    /// The simulator reports a finished shot.
    pub fn sim_result(&self, result: SimResult) {
        self.send(Event::Result(result));
    }

    /// The Test voice button.
    pub fn test(&self) {
        self.send(Event::Test);
    }

    pub fn set_results_live(&self, live: bool) {
        self.inner.results_live.store(live, Ordering::SeqCst);
    }

    /// Whether the simulator's results are being received.
    pub fn results_live(&self) -> bool {
        self.inner.results_live.load(Ordering::SeqCst)
    }

    /// The voices installed on the computer, by name.
    pub fn voices(&self) -> Vec<String> {
        lock(&self.inner.voices).clone()
    }

    /// A short, plain message while sound cannot work.
    pub fn problem(&self) -> Option<String> {
        lock(&self.inner.problem).clone()
    }

    #[cfg(test)]
    pub fn set_problem_for_test(&self, problem: Option<String>) {
        *lock(&self.inner.problem) = problem;
    }

    /// Take the events instead of a speaker.
    #[cfg(test)]
    pub fn capture_for_test(&self) -> Receiver<Event> {
        let (tx, rx) = mpsc::channel();
        *lock(&self.inner.tx) = Some(tx);
        rx
    }
}

/// Bring the voice up: its own thread for the speech engine, and the
/// listener for the simulator's results. Called once, by the GUI run.
pub fn start(ctx: &SharedContext, runtime: &tokio::runtime::Handle) {
    let (tx, rx) = mpsc::channel();
    *lock(&ctx.voice.inner.tx) = Some(tx);
    let thread_ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("voice".to_string())
        // The engine is created on its own thread: Windows speech objects
        // belong to the thread that made them.
        .spawn(move || run(thread_ctx, rx, engine::system()));
    if let Err(e) = spawned {
        ctx.logger
            .error(format!("Voice: could not start the voice thread: {e}"));
        return;
    }
    runtime.spawn(ogs::run(ctx.clone()));
}

fn snapshot(ctx: &SharedContext) -> Snapshot {
    // Outside the UI lock: the driver's status takes its own locks.
    let status = ctx.monitor_status();
    let results_live = ctx.voice.results_live();
    ctx.read_ui(|ui| {
        let link = ui.monitor_link.or(status.as_ref().map(|s| s.link));
        Snapshot {
            settings: ui.settings.voice.clone(),
            results_live,
            monitor_connected: link == Some(MonitorLinkState::Connected),
            monitor_armed: status.as_ref().is_some_and(|s| s.armed),
            monitor_busy: ui.ball_wait.processing,
            aligning: ui.remote_arm_held,
            simulator_connected: ui.simulator_link.phase == SimulatorPhase::Connected,
        }
    })
}

fn run(ctx: SharedContext, rx: Receiver<Event>, mut speaker: Box<dyn engine::Speaker>) {
    let voice = ctx.voice.clone();
    let voices = speaker.voices();
    ctx.logger
        .info(format!("Voice: ready, {} voice(s) installed", voices.len()));
    *lock(&voice.inner.voices) = voices;
    let mut coordinator = Coordinator::default();
    let mut checked: Option<Instant> = None;
    loop {
        let event = match rx.recv_timeout(TICK) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let now = Instant::now();
        let snap = snapshot(&ctx);
        let mut actions = match event {
            Some(Event::Shot(numbers)) => coordinator.on_shot(numbers, now, &snap),
            Some(Event::NotRead) => coordinator.on_not_read(now, &snap),
            Some(Event::Result(result)) => coordinator.on_result(result, now, &snap),
            Some(Event::Test) => coordinator.on_test(&snap),
            None => Vec::new(),
        };
        actions.extend(coordinator.tick(now, &snap));
        for action in actions {
            match action {
                Action::Stop => speaker.stop(),
                Action::Speak(text) => {
                    let opts = engine::SpeakOpts {
                        voice: snap.settings.voice_name.clone(),
                        volume: snap.settings.volume.min(settings::VOLUME_MAX),
                        speed: snap.settings.speed,
                    };
                    match speaker.speak(&text, &opts) {
                        Ok(()) => ctx.logger.info(format!("Voice: \"{text}\"")),
                        Err(e) => ctx
                            .logger
                            .warn(format!("Voice: could not say \"{text}\": {e}")),
                    }
                    // The Settings message follows a failure at once.
                    checked = None;
                }
            }
        }
        if checked.is_none_or(|at| now.duration_since(at) >= PROBLEM_CHECK) {
            checked = Some(now);
            let problem = speaker.problem();
            let mut shown = lock(&voice.inner.problem);
            if *shown != problem {
                *shown = problem;
                drop(shown);
                ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(tag: &str) -> (crate::testdirs::TempDirGuard, SharedContext) {
        let guard = crate::testdirs::TempDirGuard::new(tag);
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let ctx = SharedContext::new_in_dir(guard.path().to_path_buf(), tx);
        (guard, ctx)
    }

    #[test]
    fn a_recorded_shot_reaches_the_voice_and_a_misread_is_not_read() {
        let (_guard, ctx) = ctx("voice-record");
        let events = ctx.voice.capture_for_test();
        ctx.record_shot(ShotRecord {
            shot_number: 1,
            ball_speed: 112.2,
            carry: Some(148.0),
            total: Some(161.0),
            ..Default::default()
        });
        ctx.record_shot(ShotRecord {
            shot_number: 2,
            ball_speed: 0.0,
            ..Default::default()
        });
        let got: Vec<Event> = events.try_iter().collect();
        assert_eq!(got.len(), 2);
        match &got[0] {
            Event::Shot(numbers) => {
                assert_eq!(numbers.ball_speed, Some(112.2));
                assert_eq!(numbers.carry, Some(148.0));
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(got[1], Event::NotRead);
    }

    #[test]
    fn stored_shots_loaded_at_startup_are_never_spoken() {
        let (_guard, ctx) = ctx("voice-history");
        ctx.record_shot(ShotRecord {
            shot_number: 1,
            ball_speed: 100.0,
            ..Default::default()
        });
        ctx.drain_shot_store();
        // From here on the voice listens: loading what is on disk is silent.
        let events = ctx.voice.capture_for_test();
        ctx.load_shot_store();
        assert!(events.try_iter().next().is_none());
    }

    #[test]
    fn before_start_nothing_is_sent_anywhere() {
        let voice = Voice::default();
        voice.test();
        voice.shot_not_read();
        assert!(voice.voices().is_empty());
        assert!(voice.problem().is_none());
        assert!(!voice.results_live());
    }

    /// A speaker that writes down what it is told.
    struct Recorder(Arc<Mutex<Vec<String>>>);

    impl engine::Speaker for Recorder {
        fn speak(&mut self, text: &str, opts: &engine::SpeakOpts) -> Result<(), String> {
            lock(&self.0).push(format!("say[{} {}]: {text}", opts.volume, opts.voice));
            Ok(())
        }
        fn stop(&mut self) {
            lock(&self.0).push("stop".to_string());
        }
        fn voices(&mut self) -> Vec<String> {
            vec!["Test Voice".to_string()]
        }
        fn problem(&mut self) -> Option<String> {
            Some("No sound.".to_string())
        }
    }

    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn the_voice_thread_speaks_with_the_live_settings_and_stops_when_turned_off() {
        let (_guard, ctx) = ctx("voice-thread");
        ctx.update_settings(|s| {
            s.voice.volume = 40;
            s.voice.voice_name = "Test Voice".into();
        });
        let said = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = mpsc::channel();
        *lock(&ctx.voice.inner.tx) = Some(tx);
        let thread_ctx = ctx.clone();
        let recorder = Recorder(Arc::clone(&said));
        std::thread::spawn(move || run(thread_ctx, rx, Box::new(recorder)));

        ctx.record_shot(ShotRecord {
            shot_number: 1,
            ball_speed: 112.0,
            carry: Some(148.0),
            total: Some(161.0),
            ..Default::default()
        });
        wait_for("the readout", || !lock(&said).is_empty());
        assert_eq!(
            lock(&said)[0],
            "say[40 Test Voice]: Ball speed 112. Carry 148. Total 161."
        );
        wait_for("the voices and the sound message", || {
            ctx.voice.voices() == ["Test Voice"] && ctx.voice.problem().is_some()
        });

        // Off: silence at once, and nothing more is said.
        ctx.update_settings(|s| s.voice.enabled = false);
        wait_for("the stop", || {
            lock(&said).last().is_some_and(|l| l == "stop")
        });
        let count = lock(&said).len();
        ctx.voice.test();
        ctx.voice.shot_not_read();
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(lock(&said).len(), count);

        // On again: the Test voice button reads the sample.
        ctx.update_settings(|s| s.voice.enabled = true);
        ctx.voice.test();
        wait_for("the sample", || lock(&said).len() > count);
        assert!(lock(&said)[count].ends_with("Ball speed 112. Carry 148. Total 161."));
        // Ends the thread.
        *lock(&ctx.voice.inner.tx) = None;
    }
}
