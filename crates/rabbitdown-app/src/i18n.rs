//! 多言語対応（UI の文言）。
//!
//! 文言は `locales/<言語コード>.toml` に 1 言語 1 ファイルで置く。
//! `build.rs` がそれを読んで [`Lang`]・[`T`]・言語切り替えアクションを生成する。
//!
//! 言語を追加するには `locales/en.toml` をコピーして訳し、`_name` に言語名を書くだけでよい。
//! 英語にあるキーが欠けている、`{path}` などの差し込み部分が違う、といった場合はビルドが止まる。
//! 存在しないキーをコードで使うとコンパイルエラーになる。

use gpui::Global;

include!(concat!(env!("OUT_DIR"), "/i18n_gen.rs"));

impl Global for Lang {}

impl Lang {
    /// `ja`、`ja_JP.UTF-8`、`en-US` などの表記から言語を求める。
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
        let tag = tag.split(['.', '@']).next()?;
        // 完全一致（zh-hans など）を優先し、なければ先頭部分（ja-jp → ja）で探す
        Lang::ALL.into_iter().find(|l| l.code() == tag).or_else(|| {
            let primary = tag.split('-').next()?;
            Lang::ALL.into_iter().find(|l| l.code() == primary)
        })
    }

    /// 起動時の言語: 環境変数 `RABBITDOWN_LANG` → 保存済みの設定 → OS の言語 → 英語
    pub fn detect(saved: Option<&str>) -> Lang {
        std::env::var("RABBITDOWN_LANG")
            .ok()
            .and_then(|v| Lang::from_tag(&v))
            .or_else(|| saved.and_then(Lang::from_tag))
            .or_else(|| sys_locale::get_locales().find_map(|l| Lang::from_tag(&l)))
            .unwrap_or(Lang::ALL[0])
    }

    pub fn t(self, key: T) -> &'static str {
        texts(key)[self.index()]
    }

    /// 差し込み部分（`{name}`）のある文言を作る。
    fn fill(self, key: T, args: &[(&str, &str)]) -> String {
        crate::locale_format::fill(self.t(key), args)
    }

    pub fn version(self, v: &str) -> String {
        self.fill(T::Version, &[("version", v)])
    }

    pub fn saved(self, path: &str) -> String {
        self.fill(T::Saved, &[("path", path)])
    }

    pub fn save_failed(self, err: &str) -> String {
        self.fill(T::SaveFailed, &[("error", err)])
    }

    pub fn open_failed(self, path: &str, err: &str) -> String {
        self.fill(T::OpenFailed, &[("path", path), ("error", err)])
    }

    pub fn overwrite_question(self, path: &str) -> String {
        self.fill(T::OverwriteQuestion, &[("path", path)])
    }

    pub fn folder_not_found(self, dir: &str) -> String {
        self.fill(T::FolderNotFound, &[("dir", dir)])
    }

    pub fn cursor_status(self, line: usize, col: usize, chars: usize) -> String {
        let (line, col, chars) = (line.to_string(), col.to_string(), chars.to_string());
        self.fill(
            T::CursorStatus,
            &[("line", &line), ("col", &col), ("chars", &chars)],
        )
    }

    pub fn click_with(self, modifier: &str) -> String {
        self.fill(T::ClickWith, &[("modifier", modifier)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale_format::{check_against, parse, placeholders};

    #[test]
    fn tags() {
        assert_eq!(Lang::from_tag("ja_JP.UTF-8"), Some(Lang::Ja));
        assert_eq!(Lang::from_tag("ja-JP"), Some(Lang::Ja));
        assert_eq!(Lang::from_tag("JA"), Some(Lang::Ja));
        assert_eq!(Lang::from_tag("en-US"), Some(Lang::En));
        assert_eq!(Lang::from_tag("C"), None);
        assert_eq!(Lang::from_tag("fr_FR"), None);
        assert_eq!(Lang::from_tag(""), None);
    }

    #[test]
    fn saved_setting_is_used_when_no_env() {
        if std::env::var("RABBITDOWN_LANG").is_err() {
            assert_eq!(Lang::detect(Some("ja")), Lang::Ja);
            assert_eq!(Lang::detect(Some("en")), Lang::En);
        }
    }

    #[test]
    fn english_is_the_first_language() {
        assert_eq!(Lang::ALL[0], Lang::En);
        assert_eq!(Lang::En.native_name(), "English");
        assert_eq!(Lang::Ja.native_name(), "日本語");
    }

    #[test]
    fn codes_round_trip() {
        for l in Lang::ALL {
            assert_eq!(Lang::from_tag(l.code()), Some(l));
        }
    }

    #[test]
    fn parameterized_texts() {
        assert_eq!(Lang::En.saved("/a.md"), "Saved: /a.md");
        assert_eq!(
            Lang::Ja.open_failed("a.md", "x"),
            "a.md を開けませんでした: x"
        );
        assert_eq!(Lang::En.cursor_status(1, 2, 3), "Ln 1, Col 2 · 3 chars");
        assert_eq!(Lang::Ja.cursor_status(1, 2, 3), "1行 2列 · 3文字");
    }

    /// 同梱の言語ファイルを読み直し、すべての訳が空でなく、差し込み部分が揃っていること。
    #[test]
    fn bundled_locale_files_are_consistent() {
        let en = parse(include_str!("../locales/en.toml")).unwrap();
        let ja = parse(include_str!("../locales/ja.toml")).unwrap();
        assert!(check_against(&en, &ja, "ja").is_empty());
        for (k, v) in en.entries.iter().chain(&ja.entries) {
            assert!(!v.trim().is_empty(), "{k} が空です");
        }
        assert_eq!(placeholders(en.get("open_failed").unwrap()).len(), 2);
    }
}
