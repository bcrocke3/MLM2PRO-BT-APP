//! When the voice speaks: pure decisions, no sound and no clock of its own.
//!
//! A shot is held until the simulator reports that the ball has stopped,
//! then read with the simulator's own distances. Without a simulator that
//! reports results, the shot is read at once from the app's numbers.

use super::phrases::{self, ShotNumbers, SimResult};
use super::settings::VoiceSettings;
use std::time::{Duration, Instant};

/// How long a shot waits for the simulator's result before it is read from
/// the app's own numbers. Longer than any ball flight and roll.
pub const RESULT_WAIT: Duration = Duration::from_secs(20);
/// How long the unit has to stay unarmed, with the player ready to hit,
/// before the reminder plays. Longer than the pause between two shots.
pub const ARM_REMINDER_AFTER: Duration = Duration::from_secs(10);
/// Results that never came, in a row, before the simulator's results are
/// no longer waited for (until one arrives again).
const MISSES_BEFORE_DISTRUST: u8 = 2;
/// Two "not read" reports this close together are one swing.
const NOT_READ_DEBOUNCE: Duration = Duration::from_secs(3);

/// What the coordinator sees of the app at one moment.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub settings: VoiceSettings,
    /// The simulator's result feed is connected.
    pub results_live: bool,
    pub monitor_connected: bool,
    pub monitor_armed: bool,
    /// A shot is being processed or the session is being set up.
    pub monitor_busy: bool,
    /// The unit is being lined up: arming is held.
    pub aligning: bool,
    /// A simulator is connected: the player is there to hit.
    pub simulator_connected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Stop whatever is being said and say this.
    Speak(String),
    Stop,
}

#[derive(Debug)]
struct Pending {
    numbers: ShotNumbers,
    since: Instant,
}

#[derive(Debug, Default)]
pub struct Coordinator {
    pending: Option<Pending>,
    /// Results the simulator owed and never sent, in a row.
    misses: u8,
    was_enabled: bool,
    unarmed_since: Option<Instant>,
    /// The reminder played; quiet until the unit has been armed again.
    reminded: bool,
    last_not_read: Option<Instant>,
}

impl Coordinator {
    fn waits_for_result(&self, snap: &Snapshot) -> bool {
        snap.results_live && self.misses < MISSES_BEFORE_DISTRUST
    }

    fn read(&mut self, numbers: &ShotNumbers, now: Instant, snap: &Snapshot) -> Vec<Action> {
        // The reminder never talks over a readout: its wait starts again.
        self.unarmed_since = None;
        let text = phrases::shot_text(numbers, &snap.settings);
        if text.is_empty() {
            let _ = now;
            return Vec::new();
        }
        vec![Action::Speak(text)]
    }

    /// A new measured shot.
    pub fn on_shot(&mut self, numbers: ShotNumbers, now: Instant, snap: &Snapshot) -> Vec<Action> {
        if !snap.settings.enabled || numbers.is_putt() {
            return Vec::new();
        }
        self.unarmed_since = None;
        if self.waits_for_result(snap) {
            // The older readout stops now; this one follows the ball.
            self.pending = Some(Pending {
                numbers,
                since: now,
            });
            return vec![Action::Stop];
        }
        self.pending = None;
        let mut actions = self.read(&numbers, now, snap);
        if actions.is_empty() {
            actions.push(Action::Stop);
        }
        actions
    }

    /// A swing the launch monitor could not measure.
    pub fn on_not_read(&mut self, now: Instant, snap: &Snapshot) -> Vec<Action> {
        if !snap.settings.enabled {
            return Vec::new();
        }
        if self
            .last_not_read
            .is_some_and(|last| now.duration_since(last) < NOT_READ_DEBOUNCE)
        {
            return Vec::new();
        }
        self.last_not_read = Some(now);
        self.pending = None;
        self.unarmed_since = None;
        vec![Action::Speak(phrases::SHOT_NOT_READ.to_string())]
    }

    /// The simulator says the ball has stopped.
    pub fn on_result(&mut self, result: SimResult, now: Instant, snap: &Snapshot) -> Vec<Action> {
        self.misses = 0;
        let Some(pending) = self.pending.take() else {
            // A shot this app did not send, or one already read.
            return Vec::new();
        };
        if !snap.settings.enabled {
            return Vec::new();
        }
        self.read(&pending.numbers.with_result(&result), now, snap)
    }

    /// The Test voice button: a sample shot with the current settings.
    pub fn on_test(&mut self, snap: &Snapshot) -> Vec<Action> {
        if !snap.settings.enabled {
            return Vec::new();
        }
        let text = phrases::shot_text(&phrases::sample_shot(), &snap.settings);
        if text.is_empty() {
            return vec![Action::Stop];
        }
        vec![Action::Speak(text)]
    }

    /// Called several times a second.
    pub fn tick(&mut self, now: Instant, snap: &Snapshot) -> Vec<Action> {
        let mut actions = Vec::new();
        if !snap.settings.enabled {
            if self.was_enabled {
                // Turned off mid-sentence: silence at once.
                actions.push(Action::Stop);
            }
            self.was_enabled = false;
            self.pending = None;
            self.unarmed_since = None;
            return actions;
        }
        self.was_enabled = true;

        if let Some(pending) = &self.pending {
            let lost = !snap.results_live;
            let late = now.duration_since(pending.since) >= RESULT_WAIT;
            if lost || late {
                if late && !lost {
                    self.misses = self.misses.saturating_add(1);
                }
                if let Some(pending) = self.pending.take() {
                    actions.extend(self.read(&pending.numbers, now, snap));
                }
                return actions;
            }
        }

        if snap.monitor_armed {
            self.reminded = false;
        }
        let ready_but_unarmed = snap.settings.arm_reminder
            && snap.monitor_connected
            && snap.simulator_connected
            && !snap.monitor_armed
            && !snap.monitor_busy
            && !snap.aligning
            && self.pending.is_none();
        if !ready_but_unarmed {
            self.unarmed_since = None;
            return actions;
        }
        let since = *self.unarmed_since.get_or_insert(now);
        if !self.reminded && now.duration_since(since) >= ARM_REMINDER_AFTER {
            self.reminded = true;
            actions.push(Action::Speak(phrases::NOT_ARMED.to_string()));
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap() -> Snapshot {
        Snapshot {
            settings: VoiceSettings::default(),
            results_live: false,
            monitor_connected: true,
            monitor_armed: true,
            monitor_busy: false,
            aligning: false,
            simulator_connected: true,
        }
    }

    fn shot() -> ShotNumbers {
        phrases::sample_shot()
    }

    const DEFAULT_TEXT: &str = "Ball speed 112. Carry 148. Total 161.";

    fn speak(text: &str) -> Vec<Action> {
        vec![Action::Speak(text.to_string())]
    }

    #[test]
    fn without_a_result_feed_the_shot_is_read_at_once() {
        let mut c = Coordinator::default();
        let t = Instant::now();
        assert_eq!(c.on_shot(shot(), t, &snap()), speak(DEFAULT_TEXT));
        // Read exactly once.
        assert!(c.tick(t + Duration::from_secs(30), &snap()).is_empty());
    }

    #[test]
    fn with_a_result_feed_the_voice_waits_for_the_ball_to_stop() {
        let mut c = Coordinator::default();
        let live = Snapshot {
            results_live: true,
            ..snap()
        };
        let t = Instant::now();
        assert_eq!(c.on_shot(shot(), t, &live), vec![Action::Stop]);
        assert!(c.tick(t + Duration::from_secs(5), &live).is_empty());
        let result = SimResult {
            carry_m: Some(150.0 / crate::measurement::M_TO_YD),
            total_m: Some(163.0 / crate::measurement::M_TO_YD),
            ..Default::default()
        };
        assert_eq!(
            c.on_result(result, t + Duration::from_secs(8), &live),
            speak("Ball speed 112. Carry 150. Total 163.")
        );
        // Once: neither a second result nor the timeout reads it again.
        assert!(c
            .on_result(result, t + Duration::from_secs(9), &live)
            .is_empty());
        assert!(c.tick(t + Duration::from_secs(40), &live).is_empty());
    }

    #[test]
    fn a_second_shot_replaces_the_first_and_is_read_in_full() {
        let mut c = Coordinator::default();
        let t = Instant::now();
        // Without a feed: the second Speak purges the first.
        assert_eq!(c.on_shot(shot(), t, &snap()), speak(DEFAULT_TEXT));
        let mut second = shot();
        second.carry = Some(99.0);
        assert_eq!(
            c.on_shot(second.clone(), t + Duration::from_secs(1), &snap()),
            speak("Ball speed 112. Carry 99. Total 161.")
        );
        // With a feed: the first is dropped, one result, one readout.
        let live = Snapshot {
            results_live: true,
            ..snap()
        };
        let mut c = Coordinator::default();
        assert_eq!(c.on_shot(shot(), t, &live), vec![Action::Stop]);
        assert_eq!(c.on_shot(second, t, &live), vec![Action::Stop]);
        assert_eq!(
            c.on_result(SimResult::default(), t, &live),
            speak("Ball speed 112. Carry 99. Total 161.")
        );
        assert!(c.on_result(SimResult::default(), t, &live).is_empty());
    }

    #[test]
    fn a_result_that_never_comes_falls_back_and_stops_being_waited_for() {
        let mut c = Coordinator::default();
        let live = Snapshot {
            results_live: true,
            ..snap()
        };
        let mut t = Instant::now();
        for _ in 0..2 {
            assert_eq!(c.on_shot(shot(), t, &live), vec![Action::Stop]);
            assert!(c
                .tick(t + RESULT_WAIT - Duration::from_secs(1), &live)
                .is_empty());
            assert_eq!(c.tick(t + RESULT_WAIT, &live), speak(DEFAULT_TEXT));
            t += Duration::from_secs(60);
        }
        // Two misses: the next shot is read at once.
        assert_eq!(c.on_shot(shot(), t, &live), speak(DEFAULT_TEXT));
        // A result arriving proves the feed works: waiting resumes.
        assert!(c.on_result(SimResult::default(), t, &live).is_empty());
        assert_eq!(c.on_shot(shot(), t, &live), vec![Action::Stop]);
    }

    #[test]
    fn a_feed_lost_while_waiting_reads_the_shot_now() {
        let mut c = Coordinator::default();
        let live = Snapshot {
            results_live: true,
            ..snap()
        };
        let t = Instant::now();
        c.on_shot(shot(), t, &live);
        assert_eq!(
            c.tick(t + Duration::from_secs(1), &snap()),
            speak(DEFAULT_TEXT)
        );
    }

    #[test]
    fn off_says_nothing_and_stops_mid_sentence() {
        let mut c = Coordinator::default();
        let t = Instant::now();
        assert!(c.tick(t, &snap()).is_empty());
        let mut off = snap();
        off.settings.enabled = false;
        off.monitor_armed = false;
        assert_eq!(c.tick(t, &off), vec![Action::Stop]);
        assert!(c.tick(t, &off).is_empty());
        assert!(c.on_shot(shot(), t, &off).is_empty());
        assert!(c.on_not_read(t, &off).is_empty());
        assert!(c.on_test(&off).is_empty());
        // The reminder is off with it.
        assert!(c.tick(t + Duration::from_secs(120), &off).is_empty());
    }

    #[test]
    fn not_read_is_said_right_away_and_once_per_swing() {
        let mut c = Coordinator::default();
        let t = Instant::now();
        assert_eq!(c.on_not_read(t, &snap()), speak("Shot not read."));
        assert!(c
            .on_not_read(t + Duration::from_secs(1), &snap())
            .is_empty());
        assert_eq!(
            c.on_not_read(t + Duration::from_secs(10), &snap()),
            speak("Shot not read.")
        );
    }

    #[test]
    fn putts_and_empty_readouts_stay_silent() {
        let mut c = Coordinator::default();
        let t = Instant::now();
        let mut putt = shot();
        putt.club = Some("PT".into());
        assert!(c.on_shot(putt, t, &snap()).is_empty());
        // Nothing measured: the old readout stops, nothing new is said.
        assert_eq!(
            c.on_shot(ShotNumbers::default(), t, &snap()),
            vec![Action::Stop]
        );
    }

    fn unarmed() -> Snapshot {
        Snapshot {
            monitor_armed: false,
            ..snap()
        }
    }

    #[test]
    fn the_reminder_plays_once_after_the_wait() {
        let mut c = Coordinator::default();
        let t = Instant::now();
        assert!(c.tick(t, &unarmed()).is_empty());
        assert!(c
            .tick(
                t + ARM_REMINDER_AFTER - Duration::from_millis(100),
                &unarmed()
            )
            .is_empty());
        assert_eq!(
            c.tick(t + ARM_REMINDER_AFTER, &unarmed()),
            speak("Not armed. Click ARM before you swing.")
        );
        // Quiet from here on, however long it stays unarmed.
        assert!(c.tick(t + Duration::from_secs(600), &unarmed()).is_empty());
        // Armed and unarmed again: it may play again, after a full wait.
        let t2 = t + Duration::from_secs(700);
        assert!(c.tick(t2, &snap()).is_empty());
        assert!(c.tick(t2 + Duration::from_secs(1), &unarmed()).is_empty());
        assert_eq!(
            c.tick(t2 + Duration::from_secs(1) + ARM_REMINDER_AFTER, &unarmed()),
            speak("Not armed. Click ARM before you swing.")
        );
    }

    #[test]
    fn the_reminder_stays_quiet_when_the_player_is_not_ready_to_hit() {
        let t = Instant::now();
        let later = t + Duration::from_secs(120);
        let quiet = |snap: Snapshot| {
            let mut c = Coordinator::default();
            c.tick(t, &snap);
            c.tick(later, &snap).is_empty()
        };
        // In menus or with the simulator closed.
        assert!(quiet(Snapshot {
            simulator_connected: false,
            ..unarmed()
        }));
        // While lining up the unit.
        assert!(quiet(Snapshot {
            aligning: true,
            ..unarmed()
        }));
        // The unit is not connected, or is busy with a shot.
        assert!(quiet(Snapshot {
            monitor_connected: false,
            ..unarmed()
        }));
        assert!(quiet(Snapshot {
            monitor_busy: true,
            ..unarmed()
        }));
        // Turned off on its own; shots are still read.
        let mut no_reminder = unarmed();
        no_reminder.settings.arm_reminder = false;
        assert!(quiet(no_reminder.clone()));
        let mut c = Coordinator::default();
        assert_eq!(c.on_shot(shot(), t, &no_reminder), speak(DEFAULT_TEXT));
    }

    #[test]
    fn the_pause_between_shots_does_not_trigger_the_reminder() {
        let mut c = Coordinator::default();
        let t = Instant::now();
        // Unarmed for a few seconds, then a shot: the wait starts over.
        assert!(c.tick(t, &unarmed()).is_empty());
        c.on_shot(shot(), t + Duration::from_secs(8), &unarmed());
        assert!(c.tick(t + Duration::from_secs(12), &unarmed()).is_empty());
        // Armed again within the wait: never said.
        assert!(c.tick(t + Duration::from_secs(15), &snap()).is_empty());
        assert!(c.tick(t + Duration::from_secs(300), &snap()).is_empty());
    }

    #[test]
    fn the_reminder_never_talks_over_a_shot_waiting_for_its_result() {
        let mut c = Coordinator::default();
        let live = Snapshot {
            results_live: true,
            ..unarmed()
        };
        let t = Instant::now();
        c.on_shot(shot(), t, &live);
        assert!(c.tick(t + Duration::from_secs(15), &live).is_empty());
        // Read when the ball stops; the reminder's wait starts after it.
        assert_eq!(
            c.on_result(SimResult::default(), t + Duration::from_secs(16), &live),
            speak(DEFAULT_TEXT)
        );
        assert!(c.tick(t + Duration::from_secs(17), &live).is_empty());
        assert!(c.tick(t + Duration::from_secs(20), &live).is_empty());
        assert_eq!(
            c.tick(t + Duration::from_secs(17) + ARM_REMINDER_AFTER, &live),
            speak("Not armed. Click ARM before you swing.")
        );
    }

    #[test]
    fn test_voice_reads_the_sample_with_the_current_settings() {
        let mut c = Coordinator::default();
        assert_eq!(c.on_test(&snap()), speak(DEFAULT_TEXT));
        let mut numbers_only = snap();
        numbers_only.settings.wording = crate::voice::settings::VoiceWording::NumbersOnly;
        assert_eq!(c.on_test(&numbers_only), speak("112. 148. 161."));
    }
}
