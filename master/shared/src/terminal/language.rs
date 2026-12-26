use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Zh,
}

static CURRENT_LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    let code = match lang {
        Lang::En => 0,
        Lang::Zh => 1,
    };
    CURRENT_LANG.store(code, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    if CURRENT_LANG.load(Ordering::Relaxed) == 1 {
        Lang::Zh
    } else {
        Lang::En
    }
}

pub fn is_zh() -> bool {
    lang() == Lang::Zh
}

pub fn parse_lang(raw: &str) -> Lang {
    match raw.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh_cn" | "cn" | "chinese" => Lang::Zh,
        _ => Lang::En,
    }
}

impl Lang {
    pub fn text<'a>(self, en: &'a str, zh: &'a str) -> &'a str {
        match self {
            Self::En => en,
            Self::Zh => zh,
        }
    }
}

pub fn tr<'a>(en: &'a str, zh: &'a str) -> &'a str {
    lang().text(en, zh)
}

pub fn select_language(tool: &str, flag: Option<&str>) -> Lang {
    if let Some(value) = flag {
        return parse_lang(value);
    }
    let key = format!("{}_LANG", tool.to_ascii_uppercase());
    std::env::var(key)
        .as_deref()
        .map(parse_lang)
        .unwrap_or(Lang::En)
}

#[macro_export]
macro_rules! tr_format {
    ($en:literal, $zh:literal $(, $value:expr)* $(,)?) => {
        if $crate::terminal::is_zh() {
            format!($zh, $($value),*)
        } else {
            format!($en, $($value),*)
        }
    };
}
