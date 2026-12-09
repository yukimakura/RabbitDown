//! Rope 上のテキスト境界・座標変換ユーティリティ。
//!
//! オフセットはすべて UTF-8 のバイトオフセット。IME 連携用に UTF-16 との
//! 相互変換も提供する。

use ropey::Rope;
use unicode_segmentation::UnicodeSegmentation;

/// 行番号（0始まり）→ その行の開始バイトオフセット。
pub fn line_start(rope: &Rope, line: usize) -> usize {
    rope.line_to_byte(line.min(rope.len_lines()))
}

/// 行番号 → 改行を含まない行末のバイトオフセット。
pub fn line_end(rope: &Rope, line: usize) -> usize {
    let line = line.min(rope.len_lines().saturating_sub(1));
    let start = rope.line_to_byte(line);
    let slice = rope.line(line);
    let mut len = slice.len_bytes();
    // 末尾の改行（\n または \r\n）を除く
    if len > 0 && slice.byte(len - 1) == b'\n' {
        len -= 1;
        if len > 0 && slice.byte(len - 1) == b'\r' {
            len -= 1;
        }
    }
    start + len
}

/// バイトオフセット → 行番号。
pub fn line_of(rope: &Rope, offset: usize) -> usize {
    rope.byte_to_line(offset.min(rope.len_bytes()))
}

/// 行の内容（改行を含まない）。
pub fn line_text(rope: &Rope, line: usize) -> String {
    let start = line_start(rope, line);
    let end = line_end(rope, line);
    rope.byte_slice(start..end).to_string()
}

/// `offset` の直前の書記素クラスタ境界。
pub fn prev_grapheme(rope: &Rope, offset: usize) -> usize {
    if offset == 0 {
        return 0;
    }
    let line = line_of(rope, offset);
    let start = line_start(rope, line);
    if offset == start {
        // 前の行の改行をまたぐ（\r\n はまとめて1つ）
        let prev_end = line_end(rope, line - 1);
        return prev_end;
    }
    let text = line_text(rope, line);
    let local = offset - start;
    text.grapheme_indices(true)
        .map(|(i, _)| i)
        .take_while(|&i| i < local)
        .last()
        .map(|i| start + i)
        .unwrap_or(start)
}

/// `offset` の直後の書記素クラスタ境界。
pub fn next_grapheme(rope: &Rope, offset: usize) -> usize {
    let len = rope.len_bytes();
    if offset >= len {
        return len;
    }
    let line = line_of(rope, offset);
    let start = line_start(rope, line);
    let end = line_end(rope, line);
    if offset >= end {
        // 改行をまたいで次の行頭へ
        return line_start(rope, line + 1).min(len);
    }
    let text = line_text(rope, line);
    let local = offset - start;
    text.grapheme_indices(true)
        .map(|(i, g)| i + g.len())
        .find(|&e| e > local)
        .map(|e| start + e)
        .unwrap_or(end)
}

fn is_word_char(s: &str) -> bool {
    s.chars().any(|c| c.is_alphanumeric() || c == '_')
}

/// 単語単位で左へ移動した位置。
pub fn prev_word_start(rope: &Rope, offset: usize) -> usize {
    let line = line_of(rope, offset);
    let start = line_start(rope, line);
    if offset == start {
        return prev_grapheme(rope, offset);
    }
    let text = line_text(rope, line);
    let local = offset - start;
    let mut result = 0;
    for (i, w) in text.split_word_bound_indices() {
        if i >= local {
            break;
        }
        if is_word_char(w) {
            result = i;
        }
    }
    start + result
}

/// 単語単位で右へ移動した位置。
pub fn next_word_end(rope: &Rope, offset: usize) -> usize {
    let line = line_of(rope, offset);
    let start = line_start(rope, line);
    let end = line_end(rope, line);
    if offset >= end {
        return next_grapheme(rope, offset);
    }
    let text = line_text(rope, line);
    let local = offset - start;
    for (i, w) in text.split_word_bound_indices() {
        let e = i + w.len();
        if e > local && is_word_char(w) {
            return start + e;
        }
    }
    end
}

/// `offset` を含む単語の範囲（ダブルクリック選択用）。単語でなければ1書記素。
pub fn word_range_at(rope: &Rope, offset: usize) -> std::ops::Range<usize> {
    let line = line_of(rope, offset);
    let start = line_start(rope, line);
    let text = line_text(rope, line);
    let local = offset - start;
    for (i, w) in text.split_word_bound_indices() {
        if local >= i && local < i + w.len() {
            return start + i..start + i + w.len();
        }
    }
    offset..offset
}

/// バイトオフセット → UTF-16 コードユニットのオフセット。
pub fn offset_to_utf16(rope: &Rope, offset: usize) -> usize {
    rope.char_to_utf16_cu(rope.byte_to_char(offset.min(rope.len_bytes())))
}

/// UTF-16 オフセット → バイトオフセット。
pub fn utf16_to_offset(rope: &Rope, utf16: usize) -> usize {
    let utf16 = utf16.min(rope.len_utf16_cu());
    rope.char_to_byte(rope.utf16_cu_to_char(utf16))
}

/// 任意のバイトオフセットを直前の char 境界に丸める。
pub fn clamp_to_char_boundary(rope: &Rope, offset: usize) -> usize {
    let offset = offset.min(rope.len_bytes());
    rope.char_to_byte(rope.byte_to_char(offset))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_bounds() {
        let r = Rope::from_str("ab\r\nあい\nx");
        assert_eq!(line_end(&r, 0), 2);
        assert_eq!(line_start(&r, 1), 4);
        assert_eq!(line_end(&r, 1), 10);
        assert_eq!(line_text(&r, 2), "x");
        assert_eq!(line_of(&r, 5), 1);
    }

    #[test]
    fn grapheme_moves_cross_lines_and_multibyte() {
        let r = Rope::from_str("aあ\r\nb");
        assert_eq!(next_grapheme(&r, 0), 1);
        assert_eq!(next_grapheme(&r, 1), 4);
        assert_eq!(next_grapheme(&r, 4), 6); // \r\n をまとめて越える
        assert_eq!(prev_grapheme(&r, 6), 4);
        assert_eq!(prev_grapheme(&r, 4), 1);
        assert_eq!(prev_grapheme(&r, 0), 0);
        assert_eq!(next_grapheme(&r, 7), 7);
    }

    #[test]
    fn grapheme_keeps_combined_emoji() {
        let s = "👨‍👩‍👧x";
        let r = Rope::from_str(s);
        let emoji_len = s.len() - 1;
        assert_eq!(next_grapheme(&r, 0), emoji_len);
        assert_eq!(prev_grapheme(&r, emoji_len), 0);
    }

    #[test]
    fn word_moves() {
        let r = Rope::from_str("hello world  foo");
        assert_eq!(next_word_end(&r, 0), 5);
        assert_eq!(next_word_end(&r, 5), 11);
        assert_eq!(prev_word_start(&r, 16), 13);
        assert_eq!(prev_word_start(&r, 13), 6);
        assert_eq!(word_range_at(&r, 7), 6..11);
    }

    #[test]
    fn utf16_roundtrip() {
        let r = Rope::from_str("a𝄞あ");
        // a=1, 𝄞=2(サロゲートペア), あ=1
        assert_eq!(offset_to_utf16(&r, 1), 1);
        assert_eq!(offset_to_utf16(&r, 5), 3);
        assert_eq!(utf16_to_offset(&r, 3), 5);
        assert_eq!(utf16_to_offset(&r, 4), 8);
        assert_eq!(utf16_to_offset(&r, 100), 8);
    }
}
