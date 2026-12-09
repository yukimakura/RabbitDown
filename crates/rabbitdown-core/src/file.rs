//! ファイルの読み込み・保存用の変換。
//!
//! エディタ内部では改行を LF に統一し、元の改行コード（LF / CRLF）を
//! 覚えておいて保存時に戻す。UTF-8 として読めないファイルはエラーにする
//! （空の内容で開いて上書きすると元の内容が失われるため）。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    /// LF に統一した本文
    pub text: String,
    pub line_ending: LineEnding,
    /// 先頭に BOM があったか（保存時に戻す）
    pub bom: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// UTF-8 として不正なバイト列（Shift_JIS など）
    NotUtf8,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::NotUtf8 => write!(f, "UTF-8 として読み込めません"),
        }
    }
}

const BOM: &str = "\u{feff}";

/// バイト列を読み込む。改行コードは多数派を採用する。
pub fn decode(bytes: &[u8]) -> Result<Loaded, LoadError> {
    let s = std::str::from_utf8(bytes).map_err(|_| LoadError::NotUtf8)?;
    let (bom, s) = match s.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let crlf = s.matches("\r\n").count();
    let lf = s.matches('\n').count() - crlf;
    let line_ending = if crlf > lf {
        LineEnding::CrLf
    } else {
        LineEnding::Lf
    };
    Ok(Loaded {
        text: s.replace("\r\n", "\n"),
        line_ending,
        bom,
    })
}

/// 保存用のバイト列を作る。
pub fn encode(text: &str, line_ending: LineEnding, bom: bool) -> Vec<u8> {
    let mut out = String::with_capacity(text.len() + 8);
    if bom {
        out.push_str(BOM);
    }
    match line_ending {
        LineEnding::Lf => out.push_str(text),
        LineEnding::CrLf => {
            // 念のため既存の CRLF を二重にしない
            for (i, part) in text.split('\n').enumerate() {
                if i > 0 {
                    out.push_str("\r\n");
                }
                out.push_str(part.strip_suffix('\r').unwrap_or(part));
            }
        }
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lf_roundtrip() {
        let l = decode(b"a\nb\n").unwrap();
        assert_eq!(l.line_ending, LineEnding::Lf);
        assert_eq!(encode(&l.text, l.line_ending, l.bom), b"a\nb\n");
    }

    #[test]
    fn crlf_roundtrip() {
        let l = decode(b"a\r\nb\r\n").unwrap();
        assert_eq!(l.text, "a\nb\n");
        assert_eq!(l.line_ending, LineEnding::CrLf);
        assert_eq!(encode(&l.text, l.line_ending, l.bom), b"a\r\nb\r\n");
        // 編集で追加した行も CRLF になる
        assert_eq!(encode("a\nb\nc", LineEnding::CrLf, false), b"a\r\nb\r\nc");
    }

    #[test]
    fn bom_roundtrip() {
        let l = decode("\u{feff}# 見出し\n".as_bytes()).unwrap();
        assert!(l.bom);
        assert_eq!(l.text, "# 見出し\n");
        assert_eq!(
            encode(&l.text, l.line_ending, l.bom),
            "\u{feff}# 見出し\n".as_bytes()
        );
    }

    #[test]
    fn rejects_non_utf8() {
        // Shift_JIS の「あ」
        assert_eq!(decode(&[0x82, 0xa0]), Err(LoadError::NotUtf8));
    }

    #[test]
    fn mixed_uses_majority() {
        let l = decode(b"a\r\nb\r\nc\n").unwrap();
        assert_eq!(l.line_ending, LineEnding::CrLf);
        assert_eq!(l.text, "a\nb\nc\n");
    }
}
