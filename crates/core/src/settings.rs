//! The few settings there are. Good defaults matter more than options here.

use crate::language::Language;
use crate::layout::LayoutKind;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub language: Language,
    pub layout: LayoutKind,
    /// Height of one row of keys, in density-independent pixels.
    pub key_height: f32,
    pub autocorrect: bool,
    pub vibration: bool,
    pub theme: Theme,
}

impl Settings {
    pub const KEY_HEIGHTS: std::ops::RangeInclusive<f32> = 42.0..=68.0;
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::French,
            layout: LayoutKind::Azerty,
            key_height: 54.0,
            autocorrect: true,
            vibration: true,
            theme: Theme::System,
        }
    }
}

impl Settings {
    /// Reads `key=value` lines. Anything missing or unreadable keeps its
    /// default, so a file from another version never prevents typing.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match (key.trim(), value.trim()) {
                ("language", code) => {
                    settings.language = Language::from_code(code).unwrap_or_default();
                }
                ("layout", "qwerty") => settings.layout = LayoutKind::Qwerty,
                ("layout", "azerty") => settings.layout = LayoutKind::Azerty,
                ("key_height", v) => {
                    if let Ok(height) = v.parse::<f32>()
                        && height.is_finite()
                    {
                        let range = Self::KEY_HEIGHTS;
                        settings.key_height = height.clamp(*range.start(), *range.end());
                    }
                }
                ("autocorrect", v) => settings.autocorrect = v != "false",
                ("vibration", v) => settings.vibration = v != "false",
                ("theme", "light") => settings.theme = Theme::Light,
                ("theme", "dark") => settings.theme = Theme::Dark,
                _ => {}
            }
        }
        settings
    }

    pub fn serialize(&self) -> String {
        let layout = match self.layout {
            LayoutKind::Azerty => "azerty",
            LayoutKind::Qwerty => "qwerty",
        };
        let theme = match self.theme {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        format!(
            "language={}\nlayout={layout}\nkey_height={}\nautocorrect={}\nvibration={}\n\
             theme={theme}\n",
            self.language.code(),
            self.key_height,
            self.autocorrect,
            self.vibration
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip() {
        let settings = Settings {
            language: Language::English,
            layout: LayoutKind::Qwerty,
            key_height: 48.5,
            autocorrect: false,
            vibration: false,
            theme: Theme::Dark,
        };
        assert_eq!(Settings::parse(&settings.serialize()), settings);
    }

    #[test]
    fn a_damaged_file_falls_back_to_defaults() {
        let parsed =
            Settings::parse("key_height=NaN\nlayout=dvorak\nlanguage=xx\n\0garbage\ntheme=");
        assert_eq!(parsed, Settings::default());
        assert_eq!(Settings::parse("key_height=9000").key_height, 68.0);
    }
}
