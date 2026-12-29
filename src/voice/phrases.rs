//! What the voice says: pure text building, no sound.

use super::settings::{Stat, VoiceDistances, VoiceSettings, VoiceWording};
use crate::measurement::{ShotRecord, M_TO_YD};

/// Said when a swing was seen but the shot could not be measured.
pub const SHOT_NOT_READ: &str = "Shot not read.";
/// Said once when the player is ready to hit and the unit is not armed.
pub const NOT_ARMED: &str = "Not armed. Click ARM before you swing.";

/// The numbers of one shot as the voice reads them. `None` is "not
/// measured": the stat is skipped, never read as zero.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShotNumbers {
    /// The club code as the simulator names it ("DR", "I7", "7I", "PW").
    pub club: Option<String>,
    /// mph, like the app shows.
    pub ball_speed: Option<f64>,
    pub club_speed: Option<f64>,
    pub smash_factor: Option<f64>,
    /// Yards.
    pub carry: Option<f64>,
    /// Yards.
    pub total: Option<f64>,
    /// Yards; positive is right of the target line.
    pub offline: Option<f64>,
    /// Degrees.
    pub launch_angle: Option<f64>,
    /// rpm.
    pub spin: Option<f64>,
    /// Yards.
    pub height: Option<f64>,
}

/// A value the launch monitor reports as 0 when it has none.
fn measured(value: f64) -> Option<f64> {
    (value.is_finite() && value > 0.0).then_some(value)
}

impl ShotNumbers {
    /// The numbers the app itself shows for a shot. Distances are the
    /// launch monitor's own; a monitor that reports none leaves them out.
    pub fn from_record(shot: &ShotRecord) -> Self {
        let club = shot.club.trim();
        Self {
            club: (!club.is_empty()).then(|| club.to_string()),
            ball_speed: measured(shot.ball_speed),
            club_speed: measured(shot.club_speed),
            smash_factor: measured(shot.smash_factor),
            carry: shot.carry.and_then(measured),
            total: shot.total.and_then(measured),
            offline: shot.side_carry.filter(|v| v.is_finite()),
            // A launch angle comes with every measured ball; 0 is a value.
            launch_angle: measured(shot.ball_speed)
                .and(Some(shot.vla))
                .filter(|v| v.is_finite()),
            spin: measured(shot.spin_rate),
            height: shot.apex.and_then(measured),
        }
    }

    /// Take the simulator's own results over the launch monitor's, so the
    /// spoken distances are the ones on the simulator's screen.
    pub fn with_result(mut self, result: &SimResult) -> Self {
        let yards = |meters: Option<f64>| meters.filter(|v| v.is_finite()).map(|m| m * M_TO_YD);
        if let Some(carry) = yards(result.carry_m) {
            self.carry = Some(carry);
        }
        if let Some(total) = yards(result.total_m) {
            self.total = Some(total);
        }
        if let Some(lateral) = yards(result.lateral_m) {
            self.offline = Some(lateral);
        }
        if let Some(height) = yards(result.height_m) {
            self.height = Some(height);
        }
        self
    }

    pub fn is_putt(&self) -> bool {
        self.club
            .as_deref()
            .is_some_and(|club| matches!(club.to_ascii_uppercase().as_str(), "PT" | "PUTTER"))
    }
}

/// What the simulator reported when the ball stopped, in metres; lateral is
/// positive to the right.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SimResult {
    pub carry_m: Option<f64>,
    pub total_m: Option<f64>,
    pub lateral_m: Option<f64>,
    pub height_m: Option<f64>,
}

/// A whole number with a thousands comma: 6200 reads "6,200".
fn whole(value: f64) -> String {
    let n = value.round() as i64;
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 {
        format!("minus {out}")
    } else {
        out
    }
}

const DIGITS: [&str; 10] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];

/// The club's name in full: "driver", "seven iron", never "D R" or "7 I".
/// `None` for a code nobody could say.
pub fn club_name(code: &str) -> Option<String> {
    let code = code.trim().to_ascii_uppercase();
    let fixed = match code.as_str() {
        "" => return None,
        "DR" | "D" | "1W" | "W1" | "DRIVER" => Some("driver"),
        "PW" => Some("pitching wedge"),
        "GW" | "AW" => Some("gap wedge"),
        "SW" => Some("sand wedge"),
        "LW" => Some("lob wedge"),
        "PT" | "PUTTER" => Some("putter"),
        _ => None,
    };
    if let Some(name) = fixed {
        return Some(name.to_string());
    }
    let letters: String = code.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    let number: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    if letters.len() + number.len() != code.len() {
        return None;
    }
    let number: usize = number.parse().ok()?;
    let kind = match letters.as_str() {
        "I" => "iron",
        "W" => "wood",
        "H" | "HY" | "U" => "hybrid",
        _ => return None,
    };
    // A wedge named by its loft: "W56" is a 56 degree wedge.
    if kind == "wood" && number >= 40 {
        return Some(format!("{number} degree wedge"));
    }
    Some(format!("{} {kind}", DIGITS.get(number)?))
}

/// "12 right", "3 left" or "on line" — never a minus sign.
fn offline_words(yards: f64) -> String {
    let rounded = yards.round() as i64;
    match rounded {
        0 => "on line".to_string(),
        n if n > 0 => format!("{n} right"),
        n => format!("{} left", -n),
    }
}

/// One shot as a sentence per stat, in the fixed order: "Ball speed 112.
/// Carry 148. Total 161." Empty when nothing is checked or measured.
pub fn shot_text(numbers: &ShotNumbers, settings: &VoiceSettings) -> String {
    let named = settings.wording == VoiceWording::NamesAndNumbers;
    let distance = |yards: f64| match settings.distances {
        VoiceDistances::Yards => yards,
        VoiceDistances::Meters => yards / M_TO_YD,
    };
    let with_name = |name: &str, value: String| {
        if named {
            format!("{name} {value}")
        } else {
            value
        }
    };
    let mut parts: Vec<String> = Vec::new();
    for stat in Stat::ALL {
        if !settings.stats.is_on(stat) {
            continue;
        }
        let part = match stat {
            Stat::Club => numbers.club.as_deref().and_then(club_name).map(|name| {
                let mut chars = name.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => name,
                }
            }),
            Stat::BallSpeed => numbers
                .ball_speed
                .map(|v| with_name("Ball speed", whole(v))),
            Stat::ClubSpeed => numbers
                .club_speed
                .map(|v| with_name("Club speed", whole(v))),
            Stat::SmashFactor => numbers
                .smash_factor
                .map(|v| with_name("Smash factor", format!("{v:.2}"))),
            Stat::Carry => numbers
                .carry
                .map(|v| with_name("Carry", whole(distance(v)))),
            Stat::Total => numbers
                .total
                .map(|v| with_name("Total", whole(distance(v)))),
            Stat::Offline => numbers.offline.map(|v| {
                let words = offline_words(distance(v));
                // The first letter starts a sentence.
                if words == "on line" {
                    "On line".to_string()
                } else {
                    words
                }
            }),
            Stat::LaunchAngle => numbers
                .launch_angle
                .map(|v| with_name("Launch angle", whole(v))),
            Stat::Spin => numbers.spin.map(|v| with_name("Spin", whole(v))),
            Stat::Height => numbers
                .height
                .map(|v| with_name("Height", whole(distance(v)))),
        };
        if let Some(part) = part {
            parts.push(part);
        }
    }
    if parts.is_empty() {
        return String::new();
    }
    parts.join(". ") + "."
}

/// The shot the Test voice button reads: every stat has a value, so each
/// checkbox can be heard.
pub fn sample_shot() -> ShotNumbers {
    ShotNumbers {
        club: Some("I7".to_string()),
        ball_speed: Some(112.0),
        club_speed: Some(84.0),
        smash_factor: Some(1.33),
        carry: Some(148.0),
        total: Some(161.0),
        offline: Some(12.0),
        launch_angle: Some(17.0),
        spin: Some(6200.0),
        height: Some(28.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::settings::VoiceStats;

    fn all_on() -> VoiceSettings {
        let mut settings = VoiceSettings::default();
        for stat in Stat::ALL {
            *settings.stats.flag_mut(stat) = true;
        }
        settings
    }

    #[test]
    fn the_default_shot_reads_ball_speed_carry_and_total() {
        assert_eq!(
            shot_text(&sample_shot(), &VoiceSettings::default()),
            "Ball speed 112. Carry 148. Total 161."
        );
    }

    #[test]
    fn every_stat_reads_in_the_fixed_order_as_in_the_request() {
        assert_eq!(
            shot_text(&sample_shot(), &all_on()),
            "Seven iron. Ball speed 112. Club speed 84. Smash factor 1.33. Carry 148. \
             Total 161. 12 right. Launch angle 17. Spin 6,200. Height 28."
        );
    }

    #[test]
    fn numbers_only_drops_the_names() {
        let mut settings = all_on();
        settings.wording = VoiceWording::NumbersOnly;
        assert_eq!(
            shot_text(&sample_shot(), &settings),
            "Seven iron. 112. 84. 1.33. 148. 161. 12 right. 17. 6,200. 28."
        );
    }

    #[test]
    fn a_missing_stat_is_skipped_and_never_zero() {
        let mut shot = sample_shot();
        shot.carry = None;
        shot.club_speed = None;
        let text = shot_text(&shot, &all_on());
        assert!(!text.contains("Carry") && !text.contains("Club speed"));
        assert!(!text.contains(" 0"));
        // A record whose monitor measured only the ball.
        let record = ShotRecord {
            ball_speed: 101.4,
            vla: 14.6,
            ..Default::default()
        };
        assert_eq!(
            shot_text(&ShotNumbers::from_record(&record), &all_on()),
            "Ball speed 101. Launch angle 15."
        );
    }

    #[test]
    fn nothing_checked_or_nothing_measured_says_nothing() {
        let settings = VoiceSettings {
            stats: VoiceStats {
                ball_speed: false,
                carry: false,
                total: false,
                ..VoiceStats::default()
            },
            ..VoiceSettings::default()
        };
        assert!(settings.stats.none_on());
        assert_eq!(shot_text(&sample_shot(), &settings), "");
        assert_eq!(
            shot_text(&ShotNumbers::default(), &VoiceSettings::default()),
            ""
        );
    }

    #[test]
    fn direction_is_left_right_or_on_line() {
        let settings = VoiceSettings {
            stats: VoiceStats {
                ball_speed: false,
                carry: false,
                total: false,
                offline: true,
                ..VoiceStats::default()
            },
            ..VoiceSettings::default()
        };
        let say = |offline: f64| {
            shot_text(
                &ShotNumbers {
                    offline: Some(offline),
                    ..Default::default()
                },
                &settings,
            )
        };
        assert_eq!(say(12.4), "12 right.");
        assert_eq!(say(-3.6), "4 left.");
        assert_eq!(say(0.4), "On line.");
        assert_eq!(say(-0.4), "On line.");
        assert!(!say(-7.0).contains('-') && !say(-7.0).contains("minus"));
    }

    #[test]
    fn clubs_are_named_in_full() {
        for (code, name) in [
            ("DR", "driver"),
            ("W3", "three wood"),
            ("3W", "three wood"),
            ("H4", "four hybrid"),
            ("I7", "seven iron"),
            ("7I", "seven iron"),
            ("i9", "nine iron"),
            ("PW", "pitching wedge"),
            ("GW", "gap wedge"),
            ("SW", "sand wedge"),
            ("LW", "lob wedge"),
            ("W56", "56 degree wedge"),
            ("PT", "putter"),
        ] {
            assert_eq!(club_name(code).as_deref(), Some(name), "{code}");
        }
        assert_eq!(club_name(""), None);
        assert_eq!(club_name("??"), None);
        // An unknown club is skipped, not spelled out.
        let mut shot = sample_shot();
        shot.club = Some("XQ".to_string());
        assert!(shot_text(&shot, &all_on()).starts_with("Ball speed"));
    }

    #[test]
    fn the_simulators_result_replaces_the_monitors_distances() {
        let record = ShotRecord {
            ball_speed: 112.0,
            carry: Some(140.0),
            total: Some(150.0),
            ..Default::default()
        };
        let numbers = ShotNumbers::from_record(&record).with_result(&SimResult {
            carry_m: Some(135.3312),
            total_m: Some(147.2184),
            lateral_m: Some(-10.9728),
            height_m: Some(25.6032),
        });
        assert_eq!(
            shot_text(&numbers, &all_on()),
            "Ball speed 112. Carry 148. Total 161. 12 left. Launch angle 0. Height 28."
        );
        let mut meters = all_on();
        meters.distances = VoiceDistances::Meters;
        assert!(shot_text(&numbers, &meters).contains("Carry 135. Total 147. 11 left."));
    }

    #[test]
    fn putts_are_recognised() {
        let putt = ShotNumbers {
            club: Some("PT".into()),
            ..Default::default()
        };
        assert!(putt.is_putt());
        assert!(!sample_shot().is_putt());
    }
}
