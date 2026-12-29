//! The computer's own speech: SAPI on Windows, `say` on macOS, eSpeak on
//! Linux. All of them work offline and play through the default speaker.

use super::settings::VoiceSpeed;

/// How one sentence is to be said.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeakOpts {
    /// The voice by its listed name; empty or unknown is the standard voice.
    pub voice: String,
    /// 0 to 100.
    pub volume: u8,
    pub speed: VoiceSpeed,
}

/// Shown in the Voice settings while no sound can come out.
pub const NO_SPEAKER: &str =
    "No speaker or headphones found, so nothing can be read out. Shots still go to the simulator.";

pub trait Speaker {
    /// Stop whatever is being said and say `text`. Returns at once.
    fn speak(&mut self, text: &str, opts: &SpeakOpts) -> Result<(), String>;
    /// Silence, at once.
    fn stop(&mut self);
    /// The voices installed on the computer, by name.
    fn voices(&mut self) -> Vec<String>;
    /// A short, plain message while sound cannot work; `None` when it can.
    fn problem(&mut self) -> Option<String>;
}

/// The speech engine of this computer.
pub fn system() -> Box<dyn Speaker> {
    #[cfg(windows)]
    {
        Box::new(sapi::Sapi::new())
    }
    #[cfg(not(windows))]
    {
        Box::new(process::ProcessSpeaker::detect())
    }
}

#[cfg(windows)]
mod sapi {
    use super::{SpeakOpts, Speaker, NO_SPEAKER};
    use crate::voice::settings::VoiceSpeed;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Media::Audio::waveOutGetNumDevs;
    use windows::Win32::Media::Speech::{
        ISpObjectToken, ISpObjectTokenCategory, ISpVoice, SpObjectTokenCategory, SpVoice,
        SPF_ASYNC, SPF_IS_NOT_XML, SPF_PURGEBEFORESPEAK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    /// Where Windows lists its voices: the classic ones and the newer ones
    /// of the Settings app's speech page.
    const CATEGORIES: [PCWSTR; 2] = [
        w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices"),
        w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices"),
    ];

    pub struct Sapi {
        voice: Option<ISpVoice>,
        /// The standard voice, as the engine started with it.
        standard: Option<ISpObjectToken>,
        tokens: Vec<(String, ISpObjectToken)>,
        /// The name of the voice in use; empty is the standard one.
        current: String,
        error: Option<String>,
    }

    impl Sapi {
        pub fn new() -> Self {
            let mut sapi = Self {
                voice: None,
                standard: None,
                tokens: Vec::new(),
                current: String::new(),
                error: None,
            };
            // SAFETY: plain COM calls on this thread, which owns every
            // object created here for its whole life.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                match CoCreateInstance::<_, ISpVoice>(&SpVoice, None, CLSCTX_ALL) {
                    Ok(voice) => {
                        sapi.standard = voice.GetVoice().ok();
                        sapi.voice = Some(voice);
                    }
                    Err(e) => {
                        sapi.error = Some(format!("Windows speech could not be started ({e})."));
                    }
                }
                sapi.tokens = list_tokens();
            }
            sapi
        }

        /// Switch to the named voice; the standard one when it is gone.
        unsafe fn select(&mut self, name: &str) {
            let Some(voice) = &self.voice else { return };
            let wanted = self
                .tokens
                .iter()
                .find(|(listed, _)| listed == name)
                .map(|(_, token)| token);
            let effective = if wanted.is_some() { name } else { "" };
            if effective == self.current {
                return;
            }
            let token = wanted.or(self.standard.as_ref());
            let set = match token {
                Some(token) => unsafe { voice.SetVoice(token) }.is_ok(),
                None => false,
            };
            if set {
                self.current = effective.to_string();
            } else if let Some(standard) = &self.standard {
                // A listed voice this engine cannot load: the standard one.
                let _ = unsafe { voice.SetVoice(standard) };
                self.current = String::new();
            }
        }
    }

    unsafe fn list_tokens() -> Vec<(String, ISpObjectToken)> {
        let mut out: Vec<(String, ISpObjectToken)> = Vec::new();
        for category_id in CATEGORIES {
            let Ok(category) = (unsafe {
                CoCreateInstance::<_, ISpObjectTokenCategory>(
                    &SpObjectTokenCategory,
                    None,
                    CLSCTX_ALL,
                )
            }) else {
                continue;
            };
            if unsafe { category.SetId(category_id, false) }.is_err() {
                continue;
            }
            let Ok(tokens) = (unsafe { category.EnumTokens(PCWSTR::null(), PCWSTR::null()) })
            else {
                continue;
            };
            let mut count = 0u32;
            if unsafe { tokens.GetCount(&mut count) }.is_err() {
                continue;
            }
            for index in 0..count {
                let Ok(token) = (unsafe { tokens.Item(index) }) else {
                    continue;
                };
                let Ok(raw) = (unsafe { token.GetStringValue(PCWSTR::null()) }) else {
                    continue;
                };
                let name = unsafe { raw.to_string() }.unwrap_or_default();
                unsafe { CoTaskMemFree(Some(raw.0 as *const _)) };
                let name = name.trim().to_string();
                if !name.is_empty() && !out.iter().any(|(listed, _)| *listed == name) {
                    out.push((name, token));
                }
            }
        }
        out
    }

    impl Speaker for Sapi {
        fn speak(&mut self, text: &str, opts: &SpeakOpts) -> Result<(), String> {
            // SAFETY: as in `new`; the strings outlive the calls.
            unsafe {
                if waveOutGetNumDevs() == 0 {
                    return Err(NO_SPEAKER.to_string());
                }
                self.select(&opts.voice);
                let Some(voice) = &self.voice else {
                    return Err(self
                        .error
                        .clone()
                        .unwrap_or_else(|| "Windows speech is not available.".to_string()));
                };
                let _ = voice.SetVolume(u16::from(opts.volume.min(100)));
                let _ = voice.SetRate(match opts.speed {
                    VoiceSpeed::Slow => -3,
                    VoiceSpeed::Normal => 0,
                    VoiceSpeed::Fast => 3,
                });
                let flags = (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0) as u32;
                match voice.Speak(&HSTRING::from(text), flags, None) {
                    Ok(()) => {
                        self.error = None;
                        Ok(())
                    }
                    Err(e) => {
                        let message = format!("Windows could not play the voice ({e}).");
                        self.error = Some(message.clone());
                        Err(message)
                    }
                }
            }
        }

        fn stop(&mut self) {
            if let Some(voice) = &self.voice {
                let flags = (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0) as u32;
                // SAFETY: as in `new`. An empty text with the purge flag
                // ends the sentence being said.
                let _ = unsafe { voice.Speak(PCWSTR::null(), flags, None) };
            }
        }

        fn voices(&mut self) -> Vec<String> {
            self.tokens.iter().map(|(name, _)| name.clone()).collect()
        }

        fn problem(&mut self) -> Option<String> {
            // SAFETY: a call without arguments.
            if unsafe { waveOutGetNumDevs() } == 0 {
                return Some(NO_SPEAKER.to_string());
            }
            self.error.clone()
        }
    }
}

/// Speech through a command-line program that talks until it exits: ending
/// the process ends the sentence.
#[cfg_attr(windows, allow(dead_code))]
mod process {
    use super::{SpeakOpts, Speaker};
    use crate::voice::settings::VoiceSpeed;
    use std::process::{Child, Command, Stdio};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Program {
        /// macOS `say`.
        Say,
        /// `espeak-ng` or `espeak`.
        Espeak(&'static str),
    }

    pub struct ProcessSpeaker {
        program: Option<Program>,
        child: Option<Child>,
        error: Option<String>,
    }

    /// The program's arguments for one sentence.
    pub fn arguments(program: Program, text: &str, opts: &SpeakOpts) -> Vec<String> {
        let volume = opts.volume.min(100);
        let mut args = Vec::new();
        match program {
            Program::Say => {
                if !opts.voice.is_empty() {
                    args.extend(["-v".to_string(), opts.voice.clone()]);
                }
                let words_per_minute = match opts.speed {
                    VoiceSpeed::Slow => 140,
                    VoiceSpeed::Normal => 180,
                    VoiceSpeed::Fast => 230,
                };
                args.extend(["-r".to_string(), words_per_minute.to_string()]);
                // The volume is an inline command of the speech text.
                args.push(format!("[[volm {:.2}]] {text}", f32::from(volume) / 100.0));
            }
            Program::Espeak(_) => {
                let words_per_minute = match opts.speed {
                    VoiceSpeed::Slow => 130,
                    VoiceSpeed::Normal => 165,
                    VoiceSpeed::Fast => 210,
                };
                // eSpeak's amplitude runs 0 to 200; 100 is its normal.
                args.extend(["-a".to_string(), (u32::from(volume) * 2).to_string()]);
                args.extend(["-s".to_string(), words_per_minute.to_string()]);
                if !opts.voice.is_empty() {
                    args.extend(["-v".to_string(), opts.voice.clone()]);
                }
                args.push("--".to_string());
                args.push(text.to_string());
            }
        }
        args
    }

    fn command(program: Program) -> Command {
        let mut cmd = Command::new(match program {
            Program::Say => "say",
            Program::Espeak(name) => name,
        });
        crate::process::no_console(&mut cmd);
        cmd
    }

    fn runs(program: Program) -> bool {
        let mut cmd = command(program);
        match program {
            // `say` has no version flag; an empty text says nothing.
            Program::Say => cmd.arg(""),
            Program::Espeak(_) => cmd.arg("--version"),
        };
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    }

    impl ProcessSpeaker {
        pub fn detect() -> Self {
            let candidates: &[Program] = if cfg!(target_os = "macos") {
                &[Program::Say]
            } else {
                &[Program::Espeak("espeak-ng"), Program::Espeak("espeak")]
            };
            let program = candidates.iter().copied().find(|p| runs(*p));
            Self {
                program,
                child: None,
                error: None,
            }
        }
    }

    impl Speaker for ProcessSpeaker {
        fn speak(&mut self, text: &str, opts: &SpeakOpts) -> Result<(), String> {
            self.stop();
            let Some(program) = self.program else {
                return Err(self.problem().unwrap_or_default());
            };
            match command(program)
                .args(arguments(program, text, opts))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(child) => {
                    self.child = Some(child);
                    self.error = None;
                    Ok(())
                }
                Err(e) => {
                    let message = format!("The voice could not be started ({e}).");
                    self.error = Some(message.clone());
                    Err(message)
                }
            }
        }

        fn stop(&mut self) {
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }

        fn voices(&mut self) -> Vec<String> {
            // `say -v ?` lists "Name   locale   # sample"; the name can hold
            // spaces and ends where the wide gap starts.
            if self.program != Some(Program::Say) {
                return Vec::new();
            }
            let Ok(output) = command(Program::Say).args(["-v", "?"]).output() else {
                return Vec::new();
            };
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|line| line.split("  ").next())
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .collect()
        }

        fn problem(&mut self) -> Option<String> {
            if self.program.is_none() {
                return Some(if cfg!(target_os = "macos") {
                    "The computer's voice (say) was not found.".to_string()
                } else {
                    "No voice is installed on this computer. Install espeak-ng to hear shots."
                        .to_string()
                });
            }
            self.error.clone()
        }
    }

    impl Drop for ProcessSpeaker {
        fn drop(&mut self) {
            self.stop();
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_programs_get_voice_speed_and_volume() {
            let opts = SpeakOpts {
                voice: "Samantha".into(),
                volume: 50,
                speed: VoiceSpeed::Fast,
            };
            assert_eq!(
                arguments(Program::Say, "Carry 148.", &opts),
                ["-v", "Samantha", "-r", "230", "[[volm 0.50]] Carry 148."]
            );
            let standard = SpeakOpts {
                voice: String::new(),
                volume: 100,
                speed: VoiceSpeed::Normal,
            };
            assert_eq!(
                arguments(Program::Espeak("espeak-ng"), "Carry 148.", &standard),
                ["-a", "200", "-s", "165", "--", "Carry 148."]
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Talks to the real speech engine of this computer, at volume 0 so
    /// nothing is heard. Run by hand: `cargo test real_engine -- --ignored`.
    #[test]
    #[ignore = "uses the computer's real speech engine"]
    fn real_engine_speaks_silently_and_lists_voices() {
        let mut speaker = system();
        let voices = speaker.voices();
        println!("voices: {voices:?}");
        println!("problem: {:?}", speaker.problem());
        let mut opts = SpeakOpts {
            voice: String::new(),
            volume: 0,
            speed: VoiceSpeed::Fast,
        };
        speaker.speak("Ball speed 112.", &opts).expect("speaks");
        // Every listed voice loads, and a voice that is gone falls back.
        for voice in voices.iter().cloned().chain(["Gone".to_string()]) {
            opts.voice = voice.clone();
            speaker
                .speak("Carry 148.", &opts)
                .unwrap_or_else(|e| panic!("{voice}: {e}"));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        speaker.stop();
    }
}
