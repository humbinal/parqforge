//! 应用设置持久化：主题偏好 + 界面语言，存为 `%APPDATA%\ParqForge\config.toml`。
//!
//! 新增字段只需扩展结构体（`#[serde(default)]` 保证向后兼容旧文件）。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 主题偏好："system" | "light" | "dark"。
    pub theme: String,
    /// 界面语言："zh-CN" | "en"。
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            language: "zh-CN".to_string(),
        }
    }
}

impl Settings {
    fn path() -> Option<PathBuf> {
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
