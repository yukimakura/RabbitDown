//! ユーザー設定（`key = value` 形式の小さなテキストファイル）。
//!
//! 保存場所:
//! - Linux: `$XDG_CONFIG_HOME/rabbitdown/settings.conf`（未設定なら `~/.config/...`）
//! - macOS: `~/Library/Application Support/RabbitDown/settings.conf`
//! - Windows: `%APPDATA%\RabbitDown\settings.conf`

use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settings {
    values: BTreeMap<String, String>,
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        let values = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once('='))
            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
            .collect();
        Self { values }
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# RabbitDown settings\n");
        for (k, v) in &self.values {
            out.push_str(&format!("{k} = {v}\n"));
        }
        out
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.values.insert(key.to_string(), value.to_string());
    }

    pub fn path() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        let dir = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("RabbitDown"));
        #[cfg(target_os = "macos")]
        let dir = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library/Application Support/RabbitDown"));
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let dir = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|d| d.join("rabbitdown"));
        dir.map(|d| d.join("settings.conf"))
    }

    /// 読み込む（ファイルが無い・読めない場合は空の設定）。
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| std::io::Error::other("no config directory"))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_serialize() {
        let s = Settings::parse("# comment\nlanguage = ja\n\n broken line \nfoo=bar=baz\n");
        assert_eq!(s.get("language"), Some("ja"));
        assert_eq!(s.get("foo"), Some("bar=baz"));
        assert_eq!(s.get("broken line"), None);
        let mut s2 = Settings::default();
        s2.set("language", "en");
        assert_eq!(Settings::parse(&s2.to_text()).get("language"), Some("en"));
    }
}
