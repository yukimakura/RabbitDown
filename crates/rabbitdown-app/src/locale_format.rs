//! 言語ファイル（`locales/*.toml`）の読み込みと検査。
//!
//! `build.rs` からも `#[path]` で読み込んで使う（ビルド時にコードを生成するため）。
//! 形式は TOML のうち「`key = "文字列"`」の行だけ。`#` 以降はコメント。
//! 文字列のエスケープは `\"` `\\` `\n` `\t` に対応する。

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

/// 1 言語分の文言（キーの出現順を保つ）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleFile {
    pub entries: Vec<(String, String)>,
}

impl LocaleFile {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn keys(&self) -> BTreeSet<&str> {
        self.entries.iter().map(|(k, _)| k.as_str()).collect()
    }
}

pub fn parse(text: &str) -> Result<LocaleFile, String> {
    let mut entries: Vec<(String, String)> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let lineno = n + 1;
        let (key, rest) = line
            .split_once('=')
            .ok_or_else(|| format!("{lineno} 行目: `key = \"value\"` の形式ではありません"))?;
        let key = key.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(format!(
                "{lineno} 行目: キー `{key}` は英小文字・数字・_ だけで書いてください"
            ));
        }
        let value =
            parse_string(rest.trim()).map_err(|e| format!("{lineno} 行目（{key}）: {e}"))?;
        if entries.iter().any(|(k, _)| k == key) {
            return Err(format!("{lineno} 行目: キー `{key}` が重複しています"));
        }
        entries.push((key.to_string(), value));
    }
    Ok(LocaleFile { entries })
}

/// `"..."` を読み、後ろにコメント以外が続かないことを確かめる。
fn parse_string(s: &str) -> Result<String, String> {
    let mut chars = s.chars();
    if chars.next() != Some('"') {
        return Err("値は \"...\" で囲んでください".into());
    }
    let mut out = String::new();
    loop {
        match chars.next() {
            None => return Err("閉じる \" がありません".into()),
            Some('"') => break,
            Some('\\') => match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                other => return Err(format!("未対応のエスケープ: \\{}", other.unwrap_or(' '))),
            },
            Some(c) => out.push(c),
        }
    }
    let rest: String = chars.collect();
    let rest = rest.trim();
    if !rest.is_empty() && !rest.starts_with('#') {
        return Err(format!("値の後ろに余分な文字があります: {rest}"));
    }
    Ok(out)
}

/// `{name}` 形式の差し込み部分の名前一覧。
pub fn placeholders(s: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = s;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                let name = &after[..end];
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    out.insert(name.to_string());
                }
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    out
}

/// 基準の言語（英語）と比べ、キーの過不足と差し込み部分の食い違いを調べる。
/// 問題があればその一覧を返す。
pub fn check_against(reference: &LocaleFile, other: &LocaleFile, other_name: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let ref_keys = reference.keys();
    let other_keys = other.keys();
    for k in ref_keys.difference(&other_keys) {
        errors.push(format!("{other_name}: キー `{k}` の訳がありません"));
    }
    for k in other_keys.difference(&ref_keys) {
        errors.push(format!("{other_name}: キー `{k}` は基準の言語にありません"));
    }
    for (k, v) in &reference.entries {
        if let Some(ov) = other.get(k) {
            let (a, b) = (placeholders(v), placeholders(ov));
            if a != b {
                errors.push(format!(
                    "{other_name}: `{k}` の差し込み部分が違います（基準 {a:?} / この言語 {b:?}）"
                ));
            }
        }
    }
    errors
}

/// `snake_case` → `CamelCase`（`zh-hans` のような言語コードにも使う）。
pub fn camel(s: &str) -> String {
    s.split(['_', '-'])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// 差し込み部分を値で置き換える。
pub fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// 言語コード → 文言（並べ替え用）
pub type Locales = BTreeMap<String, LocaleFile>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_strings_comments_and_escapes() {
        let f = parse("# c\n_name = \"English\"\nhello = \"Hi \\\"you\\\"\\n\" # trailing\n\n")
            .unwrap();
        assert_eq!(f.get("_name"), Some("English"));
        assert_eq!(f.get("hello"), Some("Hi \"you\"\n"));
    }

    #[test]
    fn rejects_bad_lines() {
        assert!(parse("Key = \"x\"").is_err()); // 大文字のキー
        assert!(parse("k = x").is_err()); // 引用符なし
        assert!(parse("k = \"x").is_err()); // 閉じ忘れ
        assert!(parse("k = \"x\" y").is_err()); // 余分な文字
        assert!(parse("k = \"a\"\nk = \"b\"").is_err()); // 重複
        assert!(parse("just text").is_err());
    }

    #[test]
    fn detects_missing_extra_and_placeholder_mismatch() {
        let en = parse("a = \"A\"\nb = \"Open {path}\"").unwrap();
        let xx = parse("b = \"{file} を開く\"\nc = \"C\"").unwrap();
        let errs = check_against(&en, &xx, "xx");
        assert_eq!(errs.len(), 3, "{errs:?}");
        assert!(errs.iter().any(|e| e.contains("`a`")));
        assert!(errs.iter().any(|e| e.contains("`c`")));
        assert!(errs.iter().any(|e| e.contains("差し込み")));
    }

    #[test]
    fn helpers() {
        assert_eq!(camel("menu_file"), "MenuFile");
        assert_eq!(camel("zh-hans"), "ZhHans");
        assert_eq!(fill("{a} and {b}", &[("a", "1"), ("b", "2")]), "1 and 2");
        assert_eq!(
            placeholders("{x} {y_1} {} {bad-name}")
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["x", "y_1"]
        );
    }
}
