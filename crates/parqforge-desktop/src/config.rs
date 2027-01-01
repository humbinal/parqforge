//! 应用偏好与窗口状态，存为 `%APPDATA%\ParqForge\config.toml`。
//!
//! 新增字段只需扩展结构体（`#[serde(default)]` 保证向后兼容旧文件）。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct WindowPlacement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 主题偏好："system" | "light" | "dark"。
    pub theme: String,
    /// 界面语言："zh-CN" | "en"。
    pub language: String,
    /// 内容密度："compact" | "comfortable"。
    pub density: String,
    pub accent: String,
    pub(crate) export: ExportPreferences,
    pub(crate) window: Option<WindowPlacement>,
}

impl gpui_kit::Global for Settings {}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            language: "zh-CN".to_string(),
            density: "compact".to_string(),
            accent: "indigo".to_string(),
            export: Default::default(),
            window: None,
        }
    }
}

impl Settings {
    fn path() -> Option<PathBuf> {
        if crate::driven() {
            return None;
        }
        directories::BaseDirs::new().map(|d| d.config_dir().join("ParqForge").join("config.toml"))
    }

    /// 读取设置；文件缺失或损坏时回退默认值。
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// 落盘（失败静默：设置持久化不应阻断应用）。
    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = toml::to_string_pretty(self) {
            let _ = std::fs::write(path, s);
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum FileFormat {
    #[default]
    Csv,
    Json,
    Jsonl,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Delimiter {
    #[default]
    Comma,
    Tab,
    Semicolon,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ExportPreferences {
    pub format: FileFormat,
    pub delimiter: Delimiter,
    pub bom: bool,
    pub header: bool,
    pub indent: bool,
}

impl Default for ExportPreferences {
    fn default() -> Self {
        Self {
            format: FileFormat::Csv,
            delimiter: Delimiter::Comma,
            bom: false,
            header: true,
            indent: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_existing_preferences_and_round_trips_window_state() {
        let mut settings: Settings = toml::from_str("theme = 'dark'\nlanguage = 'en'\n").unwrap();
        assert_eq!(settings.theme, "dark");
        assert_eq!(settings.export.format, FileFormat::Csv);
        assert!(!settings.export.bom && settings.export.header);
        settings.export.bom = true;
        settings.export.format = FileFormat::Json;
        settings.export.indent = true;
        assert!(settings.window.is_none());
        settings.window = Some(WindowPlacement {
            x: -1000.,
            y: 60.,
            width: 900.,
            height: 650.,
            maximized: true,
        });
        let saved: Settings = toml::from_str(&toml::to_string(&settings).unwrap()).unwrap();
        assert_eq!(saved.window, settings.window);
        assert_eq!(saved.export.format, FileFormat::Json);
        assert!(saved.export.bom);
        assert!(saved.export.indent);
        assert_eq!(saved.language, "en");
    }
}
