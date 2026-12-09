//! リンク先・画像パスの解決（GPUI 非依存）。

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// ブラウザ等で開く URL
    Url(String),
    /// エディタで開く Markdown ファイル
    Markdown(PathBuf),
    /// その他のローカルファイル（OS の既定アプリで開く）
    File(PathBuf),
}

fn has_scheme(s: &str) -> bool {
    // "c:/..." のようなドライブレターは除外
    match s.find(':') {
        Some(i) if i > 1 => s[..i]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')),
        _ => false,
    }
}

/// リンク先を、文書ファイルのパス（未保存なら None）を基準に解決する。
pub fn resolve(base_file: Option<&Path>, dest: &str) -> Option<Target> {
    let dest = dest.trim();
    if dest.is_empty() || dest.starts_with('#') {
        // ページ内リンクは未対応
        return None;
    }
    if has_scheme(dest) {
        return Some(Target::Url(dest.to_string()));
    }
    let path = resolve_path(base_file, dest)?;
    let is_md = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
    Some(if is_md {
        Target::Markdown(path)
    } else {
        Target::File(path)
    })
}

/// 相対パスを文書のあるディレクトリ基準で絶対化する（`#見出し` 部分は除く）。
pub fn resolve_path(base_file: Option<&Path>, dest: &str) -> Option<PathBuf> {
    let dest = dest.split('#').next().unwrap_or(dest);
    let dest = percent_decode(dest);
    let p = Path::new(&dest);
    if p.is_absolute() {
        return Some(p.to_path_buf());
    }
    let base = base_file
        .and_then(|f| f.parent().map(Path::to_path_buf))
        .or_else(|| std::env::current_dir().ok())?;
    Some(base.join(p))
}

/// `%20` などを復号する（不正な列はそのまま残す）。
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            resolve(None, "https://example.com/a?b"),
            Some(Target::Url("https://example.com/a?b".into()))
        );
        assert_eq!(
            resolve(None, "mailto:a@b.c"),
            Some(Target::Url("mailto:a@b.c".into()))
        );
        assert_eq!(resolve(None, "#section"), None);
        assert_eq!(resolve(None, ""), None);
    }

    #[test]
    fn relative_paths() {
        let base = Path::new("/docs/notes/index.md");
        assert_eq!(
            resolve(Some(base), "other.md#h"),
            Some(Target::Markdown("/docs/notes/other.md".into()))
        );
        assert_eq!(
            resolve(Some(base), "../img/a%20b.png"),
            Some(Target::File("/docs/notes/../img/a b.png".into()))
        );
        assert_eq!(
            resolve(Some(base), "/abs/x.MD"),
            Some(Target::Markdown("/abs/x.MD".into()))
        );
    }

    #[test]
    fn drive_letter_is_not_scheme() {
        assert!(!has_scheme("c:/x.md"));
        assert!(has_scheme("file:///x"));
    }

    #[test]
    fn percent() {
        assert_eq!(percent_decode("a%20b"), "a b");
        assert_eq!(percent_decode("%E3%81%82"), "あ");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
