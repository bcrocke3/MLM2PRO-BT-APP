//! The `Voice` section of `Settings.json`: what is read out after a shot and
//! how. Every key is new, so a file without the section takes the defaults.

use serde::{Deserialize, Serialize};

/// Which stats are read. Always in the order of [`Stat::ALL`]; one that is
/// off, or that the shot does not carry, is skipped.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase", default)]
pub struct VoiceStats {
    pub club: bool,
    pub ball_speed: bool,
    pub club_speed: bool,
    pub smash_factor: bool,
    pub carry: bool,
    pub total: bool,
    pub offline: bool,
    pub launch_angle: bool,
    pub spin: bool,
    pub height: bool,
}

impl Default for VoiceStats {
    fn default() -> Self {
        Self {
            club: false,
            ball_speed: true,
            club_speed: false,
            smash_factor: false,
            carry: true,
            total: true,
            offline: false,
            launch_angle: false,
            spin: false,
            height: false,
        }
    }
}

/// One stat the voice can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    Club,
    BallSpeed,
    ClubSpeed,
    SmashFactor,
    Carry,
    Total,
    Offline,
    LaunchAngle,
    Spin,
    Height,
}

impl Stat {
    /// The spoken order.
    pub const ALL: [Self; 10] = [
        Self::Club,
        Self::BallSpeed,
        Self::ClubSpeed,
        Self::SmashFactor,
        Self::Carry,
        Self::Total,
        Self::Offline,
        Self::LaunchAngle,
        Self::Spin,
        Self::Height,
    ];

    /// The checkbox label on the Settings page.
    pub fn label(self) -> &'static str {
        match self {
            Self::Club => "Club",
            Self::BallSpeed => "Ball speed",
            Self::ClubSpeed => "Club speed",
            Self::SmashFactor => "Smash factor",
            Self::Carry => "Carry distance",
            Self::Total => "Total distance",
            Self::Offline => "Distance offline",
            Self::LaunchAngle => "Launch angle",
            Self::Spin => "Spin",
            Self::Height => "Peak height",
        }
    }

    /// The setting's JSON pointer, as the one-entry list a restore button
    /// takes.
    pub fn paths(self) -> &'static [&'static str] {
        match self {
            Self::Club => &["/Voice/Stats/Club"],
            Self::BallSpeed => &["/Voice/Stats/BallSpeed"],
            Self::ClubSpeed => &["/Voice/Stats/ClubSpeed"],
            Self::SmashFactor => &["/Voice/Stats/SmashFactor"],
            Self::Carry => &["/Voice/Stats/Carry"],
            Self::Total => &["/Voice/Stats/Total"],
            Self::Offline => &["/Voice/Stats/Offline"],
            Self::LaunchAngle => &["/Voice/Stats/LaunchAngle"],
            Self::Spin => &["/Voice/Stats/Spin"],
            Self::Height => &["/Voice/Stats/Height"],
        }
    }
}

impl VoiceStats {
    pub fn is_on(&self, stat: Stat) -> bool {
        match stat {
            Stat::Club => self.club,
            Stat::BallSpeed => self.ball_speed,
            Stat::ClubSpeed => self.club_speed,
            Stat::SmashFactor => self.smash_factor,
            Stat::Carry => self.carry,
            Stat::Total => self.total,
            Stat::Offline => self.offline,
            Stat::LaunchAngle => self.launch_angle,
            Stat::Spin => self.spin,
            Stat::Height => self.height,
        }
    }

    pub fn flag_mut(&mut self, stat: Stat) -> &mut bool {
        match stat {
            Stat::Club => &mut self.club,
            Stat::BallSpeed => &mut self.ball_speed,
            Stat::ClubSpeed => &mut self.club_speed,
            Stat::SmashFactor => &mut self.smash_factor,
            Stat::Carry => &mut self.carry,
            Stat::Total => &mut self.total,
            Stat::Offline => &mut self.offline,
            Stat::LaunchAngle => &mut self.launch_angle,
            Stat::Spin => &mut self.spin,
            Stat::Height => &mut self.height,
        }
    }

    /// Whether no stat at all is checked.
    pub fn none_on(&self) -> bool {
        !Stat::ALL.iter().any(|stat| self.is_on(*stat))
    }
}

/// "Carry 148" or just "148".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum VoiceWording {
    #[default]
    NamesAndNumbers,
    NumbersOnly,
}

impl VoiceWording {
    pub const ALL: [Self; 2] = [Self::NamesAndNumbers, Self::NumbersOnly];

    pub fn label(self) -> &'static str {
        match self {
            Self::NamesAndNumbers => "Names and numbers (\"Carry 148\")",
            Self::NumbersOnly => "Numbers only (\"148\")",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum VoiceSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl VoiceSpeed {
    pub const ALL: [Self; 3] = [Self::Slow, Self::Normal, Self::Fast];

    pub fn label(self) -> &'static str {
        match self {
            Self::Slow => "Slow",
            Self::Normal => "Normal",
            Self::Fast => "Fast",
        }
    }
}

/// The unit distances are spoken in. The unit itself is never said; this
/// only has to match what the simulator shows on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum VoiceDistances {
    #[default]
    Yards,
    Meters,
}

impl VoiceDistances {
    pub const ALL: [Self; 2] = [Self::Yards, Self::Meters];

    pub fn label(self) -> &'static str {
        match self {
            Self::Yards => "Yards",
            Self::Meters => "Meters",
        }
    }
}

/// The loudest volume; also the default, so the voice carries to the
/// hitting position.
pub const VOLUME_MAX: u8 = 100;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase", default)]
pub struct VoiceSettings {
    /// The one switch: off, nothing is spoken, the arm reminder included.
    pub enabled: bool,
    pub stats: VoiceStats,
    /// "Not armed. Click ARM before you swing."
    pub arm_reminder: bool,
    pub wording: VoiceWording,
    /// The voice's name as the computer lists it. Empty, or a voice that is
    /// no longer installed: the computer's standard voice.
    pub voice_name: String,
    /// 0 to [`VOLUME_MAX`]; anything above reads as the maximum.
    pub volume: u8,
    pub speed: VoiceSpeed,
    pub distances: VoiceDistances,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            stats: VoiceStats::default(),
            arm_reminder: true,
            wording: VoiceWording::default(),
            voice_name: String::new(),
            volume: VOLUME_MAX,
            speed: VoiceSpeed::default(),
            distances: VoiceDistances::default(),
        }
    }
}

/// Every setting of the section, for the page's "N changed" and the
/// per-row restore buttons.
pub const RESTORE_PATHS: &[&str] = &[
    "/Voice/Enabled",
    "/Voice/Stats/Club",
    "/Voice/Stats/BallSpeed",
    "/Voice/Stats/ClubSpeed",
    "/Voice/Stats/SmashFactor",
    "/Voice/Stats/Carry",
    "/Voice/Stats/Total",
    "/Voice/Stats/Offline",
    "/Voice/Stats/LaunchAngle",
    "/Voice/Stats/Spin",
    "/Voice/Stats/Height",
    "/Voice/ArmReminder",
    "/Voice/Wording",
    "/Voice/VoiceName",
    "/Voice/Volume",
    "/Voice/Speed",
    "/Voice/Distances",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_requested_ones() {
        let voice = VoiceSettings::default();
        assert!(voice.enabled && voice.arm_reminder);
        let on: Vec<Stat> = Stat::ALL
            .into_iter()
            .filter(|stat| voice.stats.is_on(*stat))
            .collect();
        assert_eq!(on, [Stat::BallSpeed, Stat::Carry, Stat::Total]);
        assert_eq!(voice.wording, VoiceWording::NamesAndNumbers);
        assert_eq!(voice.speed, VoiceSpeed::Normal);
        assert_eq!(voice.volume, VOLUME_MAX);
        assert!(voice.voice_name.is_empty());
    }

    #[test]
    fn every_stat_has_its_own_key_and_restore_path() {
        let document = serde_json::to_value(VoiceSettings::default()).unwrap();
        let wrapped = serde_json::json!({ "Voice": document });
        for path in RESTORE_PATHS {
            assert!(wrapped.pointer(path).is_some(), "{path} is not a key");
        }
        for stat in Stat::ALL {
            assert!(RESTORE_PATHS.contains(&stat.paths()[0]));
            let mut stats = VoiceStats::default();
            let before = stats.is_on(stat);
            *stats.flag_mut(stat) = !before;
            assert_eq!(stats.is_on(stat), !before);
        }
    }

    #[test]
    fn a_partial_section_keeps_the_other_defaults() {
        let voice: VoiceSettings =
            serde_json::from_str(r#"{ "Enabled": false, "Stats": { "Spin": true } }"#).unwrap();
        assert!(!voice.enabled);
        assert!(voice.stats.spin && voice.stats.carry && !voice.stats.club);
        assert!(voice.arm_reminder);
    }
}
