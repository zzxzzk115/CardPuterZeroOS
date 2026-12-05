//! Display language, independent of the OS locale and filesystem names.

use self::catalog::Section;
use crate::config::{key, Config};
use std::cell::Cell;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    SimplifiedChinese,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::SimplifiedChinese];

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::English),
            "zh-CN" => Some(Self::SimplifiedChinese),
            _ => None,
        }
    }

    pub fn of(config: &Config) -> Self {
        config
            .get_str(key::LANGUAGE)
            .and_then(Self::from_code)
            .unwrap_or_default()
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::SimplifiedChinese => "zh-CN",
        }
    }

    pub fn name(self) -> &'static str {
        tr(match self {
            Self::English => "English",
            Self::SimplifiedChinese => "Simplified Chinese",
        })
    }

    pub fn choice_name(self) -> &'static str {
        if self == Self::SimplifiedChinese && language() == Language::English {
            tr("Simplified Chinese (简体中文)")
        } else {
            self.name()
        }
    }
}

thread_local! {
    // The shell and each SDK app draw on their event-loop thread.
    static CURRENT: Cell<Language> = const { Cell::new(Language::English) };
}

pub fn language() -> Language {
    CURRENT.get()
}

pub fn set_language(language: Language) {
    CURRENT.set(language);
}

/// Translate system-owned UI text. Keep file names, input and other data raw.
pub fn tr(english: &str) -> &str {
    catalog::text(language(), Section::Ui, english).unwrap_or(english)
}

/// Insert data after translating a UI template, preserving the supplied value.
pub fn tr_arg(english: &str, marker: &str, value: impl std::fmt::Display) -> String {
    tr(english).replace(marker, &value.to_string())
}

/// Interpolate multiple fields without interpreting markers within a value.
pub fn tr_args(english: &str, args: &[(&str, &str)]) -> String {
    let mut text = tr(english);
    let mut result = String::with_capacity(text.len());
    while let Some(start) = text.find('{') {
        let Some(close) = text[start..].find('}') else {
            break;
        };
        let end = start + close + 1;
        let marker = &text[start..end];
        let value = args
            .iter()
            .find_map(|&(key, value)| (key == marker).then_some(value));
        result.push_str(&text[..start]);
        result.push_str(value.unwrap_or(marker));
        text = &text[end..];
    }
    result.push_str(text);
    result
}

pub fn of_total(done: impl std::fmt::Display, total: impl std::fmt::Display) -> String {
    tr_args(
        "{done} of {total}",
        &[("{done}", &done.to_string()), ("{total}", &total.to_string())],
    )
}

pub fn territory_name<'a>(code: &str, english: &'a str) -> &'a str {
    catalog::text(language(), Section::Territory, code).unwrap_or(english)
}

pub fn zone_city(zone: &str, fallback: &str) -> String {
    if let Some(name) = catalog::text(language(), Section::City, zone) {
        return name.into();
    }
    fallback.replace('_', " ")
}

/// Display names for the fixed English XDG directories directly below home.
pub fn directory_alias(home: &Path, path: &Path) -> Option<&'static str> {
    if path.parent()? != home {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    if !matches!(name, "Desktop" | "Documents" | "Downloads" | "Music" | "Pictures" | "Public" | "Templates" | "Videos") {
        return None;
    }
    let label = catalog::text(language(), Section::Directory, name)?;
    (label != name).then_some(label)
}

pub(crate) fn app_name(file: &str) -> Option<&'static str> {
    catalog::lookup(language(), Section::AppName, file)
}

pub(crate) fn app_comment(file: &str) -> Option<&'static str> {
    catalog::lookup(language(), Section::AppComment, file)
}

mod catalog;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_startup_labels_use_the_selected_language() {
        set_language(Language::SimplifiedChinese);
        assert_eq!(tr("Starting"), "正在启动");
        assert_eq!(tr("Starting…"), "正在启动…");
        assert_eq!(tr("Starting the desktop…"), "正在启动桌面…");
        set_language(Language::English);
        assert_eq!(tr("Starting"), "Starting");
        assert_eq!(tr("Starting…"), "Starting…");
    }

    #[test]
    fn english_is_default_and_unknown_text_is_unchanged() {
        set_language(Language::default());
        assert_eq!(Language::from_code("fr"), None);
        assert_eq!(tr("Settings"), "Settings");
        set_language(Language::SimplifiedChinese);
        assert_eq!(tr("Settings"), "设置");
        assert_eq!(tr("a user supplied value"), "a user supplied value");
        set_language(Language::English);
    }

    #[test]
    fn dynamic_messages_translate_the_template_and_preserve_literal_input() {
        set_language(Language::SimplifiedChinese);
        assert_eq!(
            tr_arg("No app matches “{query}”", "{query}", "Camera"),
            "未找到与「Camera」匹配的应用"
        );
        let args = [("{code}", "000123"), ("{name}", "Device {code}")];
        assert_eq!(
            tr_args("Type {code} on {name}, then Enter", &args),
            "在 Device {code} 上输入 000123，然后按回车。"
        );
        set_language(Language::English);
        assert_eq!(
            tr_args("Type {code} on {name}, then Enter", &args),
            "Type 000123 on Device {code}, then Enter"
        );
    }

    #[test]
    fn aliases_apply_only_to_standard_directories_below_home() {
        let home = Path::new("/home/alex");
        set_language(Language::SimplifiedChinese);
        assert_eq!(directory_alias(home, &home.join("Downloads")), Some("下载"));
        assert_eq!(directory_alias(home, &home.join("work/Downloads")), None);
        assert_eq!(directory_alias(home, Path::new("/mnt/Downloads")), None);
        set_language(Language::English);
        assert_eq!(directory_alias(home, &home.join("Downloads")), None);
    }

    #[test]
    fn places_use_localized_labels_and_keep_an_english_fallback() {
        set_language(Language::SimplifiedChinese);
        assert_eq!(territory_name("CN", "China"), "中国");
        assert_eq!(territory_name("XX", "Unknown"), "Unknown");
        assert_eq!(zone_city("Europe/London", "London"), "伦敦");
        assert_eq!(zone_city("Example/Some_City", "Some_City"), "Some City");
        set_language(Language::English);
        assert_eq!(territory_name("CN", "China"), "China");
        assert_eq!(zone_city("Europe/London", "London"), "London");
    }
}
