//! 多语言。
//!
//! 词典见 crate 根 `locales/app.yaml`；`rust_i18n::i18n!` 在 `main.rs` 注册（编译期内嵌）。
//! locale 是 rust-i18n 的全局状态，本应用文案与 gpui-component 内置文案共享同一 locale，
//! 故切换语言只需 `rust_i18n::set_locale` 一次即可同时影响二者。

/// 翻译键 → 当前语言字符串（键缺失时返回键本身）。
pub fn tr(key: &str) -> String {
    rust_i18n::t!(key).to_string()
}

pub fn nullable_label(nullable: bool) -> String {
    tr(if nullable {
        "inspector.yes"
    } else {
        "inspector.no"
    })
}

/// 把配置里的语言值规范化为受支持的 locale（默认 zh-CN）。
pub fn normalize_locale(lang: &str) -> &'static str {
    match lang.trim().to_ascii_lowercase().as_str() {
        "en" | "en-us" | "english" => "en",
        _ => "zh-CN",
    }
}

/// 应用语言（设置全局 locale；同时影响 gpui-component 内置文案）。
pub fn apply_locale(lang: &str) {
    rust_i18n::set_locale(normalize_locale(lang));
}

#[cfg(test)]
mod tests {
    #[test]
    fn english_catalog_does_not_fall_back_to_chinese() {
        let han = regex::Regex::new(r"\p{Han}").unwrap();
        let keys = include_str!("../locales/app.yaml")
            .lines()
            .filter_map(|line| line.strip_suffix(':'))
            .filter(|key| key.contains('.') && !key.starts_with('#'));
        for key in keys {
            let text = rust_i18n::t!(key, locale = "en");
            assert!(!text.is_empty() && !han.is_match(&text), "{key}: {text}");
        }
    }

    #[test]
    fn nullable_labels_are_translated_in_both_languages() {
        // YAML 可能将未加引号的 Yes / No 解析成布尔值，导致英文文案回退到中文。
        for (locale, yes, no) in [("en", "Yes", "No"), ("zh-CN", "是", "否")] {
            assert_eq!(rust_i18n::t!("inspector.yes", locale = locale), yes);
            assert_eq!(rust_i18n::t!("inspector.no", locale = locale), no);
        }
    }
}
