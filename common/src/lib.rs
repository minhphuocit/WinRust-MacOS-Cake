//! Upstream language support, adapted to per-user Rebuild configuration.
use std::{path::PathBuf, sync::atomic::{AtomicU8, Ordering::Relaxed}};
pub mod config;
pub mod style;
pub mod settings;
pub mod caption;
pub mod blur;

/// The UI languages. English by default; the choice lives in %LOCALAPPDATA%\WinRustRebuild\lang.txt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Ru,
    Ja,
    Pt,
    Zh,
}

impl Lang {
    /// The name of the language in itself (for the switch button).
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ru => "Русский",
            Lang::Ja => "日本語",
            Lang::Pt => "Português",
            Lang::Zh => "简体中文",
        }
    }
    /// The language after this one: the switch button goes round them.
    pub fn next(self) -> Lang {
        match self {
            Lang::En => Lang::Ru,
            Lang::Ru => Lang::Ja,
            Lang::Ja => Lang::Pt,
            Lang::Pt => Lang::Zh,
            Lang::Zh => Lang::En,
        }
    }
    fn code(self) -> &'static str {
        ["en", "ru", "ja", "pt", "zh"][self as usize]
    }
    /// The language of a code or a lang.txt line (`en`, `ru`, `ja`, `pt`, `zh`; `zh-CN` and `zh_CN` work too).
    pub fn parse(s: &str) -> Lang {
        let s = s.trim().to_ascii_lowercase();
        match s.get(..2) {
            Some("ru") => Lang::Ru,
            Some("ja") => Lang::Ja,
            Some("pt") => Lang::Pt,
            Some("zh") => Lang::Zh,
            _ => Lang::En,
        }
    }
}

static LANG: AtomicU8 = AtomicU8::new(u8::MAX); // MAX = not read yet, else a `Lang`

fn file() -> Option<PathBuf> {
    config::file("lang.txt").ok()
}

/// The current language at run time. In code that has unit tests use `lang!()` instead: it is always Russian under `cargo test`.
pub fn lang() -> Lang {
    match LANG.load(Relaxed) {
        0 => Lang::En,
        1 => Lang::Ru,
        2 => Lang::Ja,
        3 => Lang::Pt,
        4 => Lang::Zh,
        _ => {
            let l = file().and_then(|f| config::read_text(&f).ok()).map_or(Lang::En, |s| Lang::parse(&s));
            LANG.store(l as u8, Relaxed);
            l
        }
    }
}

/// Switches this process and writes the choice for the other programs (they pick it up when they start).
/// False: the file could not be written (an unelevated installer, a user without rights on %ProgramData%), so the
/// other programs keep their language; the caller can say so instead of promising a restart that changes nothing.
pub fn set_lang(l: Lang) -> bool {
    if let Some(f) = file() {
        if config::write_text(&f, l.code()).is_ok() {
            LANG.store(l as u8, Relaxed);
            return true;
        }
    }
    false
}

/// `lang!()`: the current `Lang`. `cfg!(test)` is checked in the calling crate, so its unit tests keep their Russian expectations.
#[macro_export]
macro_rules! lang {
    () => {
        if cfg!(test) { $crate::Lang::Ru } else { $crate::lang() }
    };
}

/// `en!()`: true for English only.
#[macro_export]
macro_rules! en {
    () => {
        $crate::lang!() == $crate::Lang::En
    };
}

/// `dot!()`: true where the decimal separator is a dot (English, Japanese, Chinese); Russian and Portuguese use a comma.
#[macro_export]
macro_rules! dot {
    () => {
        matches!($crate::lang!(), $crate::Lang::En | $crate::Lang::Ja | $crate::Lang::Zh)
    };
}

/// `t!("русский", "english", ja: "日本語", pt: "português", zh: "中文")`: a text in the current language.
/// Without `ja:`/`pt:`/`zh:` those languages show the English text.
#[macro_export]
macro_rules! t {
    ($ru:expr, $en:expr, ja: $ja:expr, pt: $pt:expr, zh: $zh:expr $(,)?) => {
        match $crate::lang!() {
            $crate::Lang::Ru => $ru,
            $crate::Lang::En => $en,
            $crate::Lang::Ja => $ja,
            $crate::Lang::Pt => $pt,
            $crate::Lang::Zh => $zh,
        }
    };
    ($ru:expr, $en:expr, ja: $ja:expr, pt: $pt:expr $(,)?) => {
        match $crate::lang!() {
            $crate::Lang::Ru => $ru,
            $crate::Lang::En => $en,
            $crate::Lang::Ja => $ja,
            $crate::Lang::Pt => $pt,
            $crate::Lang::Zh => $en,
        }
    };
    ($ru:expr, $en:expr, zh: $zh:expr $(,)?) => {
        match $crate::lang!() {
            $crate::Lang::Ru => $ru,
            $crate::Lang::Zh => $zh,
            _ => $en,
        }
    };
    ($ru:expr, $en:expr) => {
        if $crate::lang!() == $crate::Lang::Ru { $ru } else { $en }
    };
}

/// `tf!("русский {}", "english {}", ja: "日本語 {}", pt: "português {}", zh: "中文 {}", args...)`: format! in the current
/// language (all templates are checked at compile time). Without `ja:`/`pt:`/`zh:` those languages use the English one.
#[macro_export]
macro_rules! tf {
    ($ru:literal, $en:literal, ja: $ja:literal, pt: $pt:literal, zh: $zh:literal $(, $a:expr)* $(,)?) => {
        match $crate::lang!() {
            $crate::Lang::Ru => format!($ru $(, $a)*),
            $crate::Lang::En => format!($en $(, $a)*),
            $crate::Lang::Ja => format!($ja $(, $a)*),
            $crate::Lang::Pt => format!($pt $(, $a)*),
            $crate::Lang::Zh => format!($zh $(, $a)*),
        }
    };
    ($ru:literal, $en:literal, ja: $ja:literal, pt: $pt:literal $(, $a:expr)* $(,)?) => {
        match $crate::lang!() {
            $crate::Lang::Ru => format!($ru $(, $a)*),
            $crate::Lang::En => format!($en $(, $a)*),
            $crate::Lang::Ja => format!($ja $(, $a)*),
            $crate::Lang::Pt => format!($pt $(, $a)*),
            $crate::Lang::Zh => format!($en $(, $a)*),
        }
    };
    ($ru:literal, $en:literal, zh: $zh:literal $(, $a:expr)* $(,)?) => {
        match $crate::lang!() {
            $crate::Lang::Ru => format!($ru $(, $a)*),
            $crate::Lang::Zh => format!($zh $(, $a)*),
            _ => format!($en $(, $a)*),
        }
    };
    ($ru:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::lang!() == $crate::Lang::Ru { format!($ru $(, $a)*) } else { format!($en $(, $a)*) }
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn tests_run_in_russian() {
        assert_eq!(t!("да", "yes"), "да");
        assert_eq!(tf!("{} шт", "{} pcs", 3), "3 шт");
        assert_eq!(t!("да", "yes", ja: "はい", pt: "sim", zh: "是"), "да");
        assert_eq!(tf!("{} шт", "{} pcs", ja: "{} 個", pt: "{} un.", zh: "{} 个", 3), "3 шт");
    }

    #[test]
    fn lang_codes() {
        use super::Lang;
        assert_eq!(Lang::parse(" pt-BR "), Lang::Pt);
        assert_eq!(Lang::parse("ZH-cn"), Lang::Zh);
        assert_eq!(Lang::parse("zh_Hans"), Lang::Zh);
        assert_eq!(Lang::Zh.next(), Lang::En);
        assert_eq!(Lang::parse("JA"), Lang::Ja);
        assert_eq!(Lang::parse("ru"), Lang::Ru);
        assert_eq!(Lang::parse("x"), Lang::En);
        assert_eq!(Lang::Pt.next(), Lang::Zh);
    }
}
