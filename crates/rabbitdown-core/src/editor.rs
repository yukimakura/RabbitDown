//! エディタの編集状態（UI非依存）。
//!
//! ドキュメント・選択範囲・IME の未確定範囲・履歴をまとめて持ち、
//! キー操作に対応する編集コマンドを提供する。

use std::ops::Range;

use crate::Document;
use crate::history::{Edit, EditKind, History};
use crate::text;

/// 選択範囲。`anchor` は選択開始点、`head` はカーソル位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(offset: usize) -> Self {
        Self {
            anchor: offset,
            head: offset,
        }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// カーソルが選択範囲の先頭側にあるか。
    pub fn reversed(&self) -> bool {
        self.head < self.anchor
    }
}

/// カーソル移動の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    /// 論理行で上下移動（表示上の折り返しを考慮した移動は UI 側で行う）
    Up,
    Down,
    DocStart,
    DocEnd,
}

#[derive(Debug, Default, Clone)]
pub struct EditorState {
    doc: Document,
    selection: Selection,
    /// IME の未確定文字列の範囲
    marked: Option<Range<usize>>,
    history: History,
    /// 変更のたびに増える。描画キャッシュの無効化に使う。
    version: u64,
    /// 最後に保存した時点の version
    saved_version: u64,
}

impl EditorState {
    pub fn new(text: &str) -> Self {
        Self {
            doc: Document::from_str(text),
            ..Default::default()
        }
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    pub fn text(&self) -> String {
        self.doc.text().to_string()
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn cursor(&self) -> usize {
        self.selection.head
    }

    pub fn marked_range(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    pub fn mark_saved(&mut self) {
        self.saved_version = self.version;
    }

    pub fn len(&self) -> usize {
        self.doc.text().len_bytes()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn selected_text(&self) -> String {
        let r = self.selection.range();
        self.doc.text().byte_slice(r).to_string()
    }

    fn clamp(&self, offset: usize) -> usize {
        text::clamp_to_char_boundary(self.doc.text(), offset)
    }

    // ---- 選択・移動 ----

    pub fn set_selection(&mut self, selection: Selection) {
        self.marked = None;
        self.selection = Selection {
            anchor: self.clamp(selection.anchor),
            head: self.clamp(selection.head),
        };
        self.history.break_group();
    }

    /// カーソルを `offset` に置く。`extend` なら選択を伸ばす。
    pub fn set_cursor(&mut self, offset: usize, extend: bool) {
        let offset = self.clamp(offset);
        let anchor = if extend {
            self.selection.anchor
        } else {
            offset
        };
        self.set_selection(Selection {
            anchor,
            head: offset,
        });
    }

    pub fn select_all(&mut self) {
        self.set_selection(Selection {
            anchor: 0,
            head: self.len(),
        });
    }

    pub fn select_word_at(&mut self, offset: usize) {
        let r = text::word_range_at(self.doc.text(), self.clamp(offset));
        self.set_selection(Selection {
            anchor: r.start,
            head: r.end,
        });
    }

    pub fn select_line_at(&mut self, offset: usize) {
        let rope = self.doc.text();
        let line = text::line_of(rope, offset);
        let start = text::line_start(rope, line);
        let end = if line + 1 < rope.len_lines() {
            text::line_start(rope, line + 1)
        } else {
            rope.len_bytes()
        };
        self.set_selection(Selection {
            anchor: start,
            head: end,
        });
    }

    pub fn move_cursor(&mut self, motion: Motion, extend: bool) {
        let rope = self.doc.text();
        let sel = self.selection;
        let head = sel.head;
        // 選択中に左右キー（非拡張）なら選択端へ畳む
        if !extend && !sel.is_empty() {
            match motion {
                Motion::Left => return self.set_cursor(sel.range().start, false),
                Motion::Right => return self.set_cursor(sel.range().end, false),
                _ => {}
            }
        }
        let target = match motion {
            Motion::Left => text::prev_grapheme(rope, head),
            Motion::Right => text::next_grapheme(rope, head),
            Motion::WordLeft => text::prev_word_start(rope, head),
            Motion::WordRight => text::next_word_end(rope, head),
            Motion::LineStart => {
                // スマートHome: 行頭の空白の後ろ ⇔ 行頭 をトグル
                let line = text::line_of(rope, head);
                let start = text::line_start(rope, line);
                let indent = text::line_text(rope, line)
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .map(char::len_utf8)
                    .sum::<usize>();
                if head == start + indent || indent == 0 {
                    start
                } else {
                    start + indent
                }
            }
            Motion::LineEnd => text::line_end(rope, text::line_of(rope, head)),
            Motion::Up | Motion::Down => {
                let line = text::line_of(rope, head);
                let col_chars = rope
                    .byte_slice(text::line_start(rope, line)..head)
                    .len_chars();
                let target_line = if motion == Motion::Up {
                    if line == 0 {
                        return self.set_cursor(0, extend);
                    }
                    line - 1
                } else {
                    if line + 1 >= rope.len_lines() {
                        return self.set_cursor(rope.len_bytes(), extend);
                    }
                    line + 1
                };
                let start = text::line_start(rope, target_line);
                let end = text::line_end(rope, target_line);
                let line_slice = rope.byte_slice(start..end);
                let col = col_chars.min(line_slice.len_chars());
                start + line_slice.char_to_byte(col)
            }
            Motion::DocStart => 0,
            Motion::DocEnd => rope.len_bytes(),
        };
        self.set_cursor(target, extend);
    }

    // ---- 編集の基本操作 ----

    /// 範囲を置換し、履歴に記録する。カーソルは `new_selection` に置く。
    fn apply(
        &mut self,
        range: Range<usize>,
        new_text: &str,
        kind: EditKind,
        new_selection: Selection,
    ) {
        self.apply_inner(range, new_text, kind, new_selection, false)
    }

    /// `merge` が true なら直前のトランザクションに必ずまとめる（IME の変換中など）。
    fn apply_inner(
        &mut self,
        range: Range<usize>,
        new_text: &str,
        kind: EditKind,
        new_selection: Selection,
        merge: bool,
    ) {
        // 未確定文字列の範囲は編集で無効になる（IME 経由なら呼び出し側で設定し直す）
        self.marked = None;
        let range = self.clamp(range.start)..self.clamp(range.end);
        let old_text = self.doc.text().byte_slice(range.clone()).to_string();
        if old_text == new_text {
            self.selection = new_selection;
            return;
        }
        let before = self.selection.range();
        self.doc.replace(range.clone(), new_text);
        self.version += 1;
        // 呼び出し側の計算違いで文字の途中を指さないよう丸める
        let new_selection = Selection {
            anchor: self.clamp(new_selection.anchor),
            head: self.clamp(new_selection.head),
        };
        self.selection = new_selection;
        let edit = Edit {
            range,
            old_text,
            new_text: new_text.to_string(),
        };
        if merge {
            self.history.record_merged(edit, new_selection.range());
        } else {
            self.history
                .record(edit, kind, before, new_selection.range());
        }
    }

    /// 選択範囲（または IME 未確定範囲）を `s` で置き換える。通常の文字入力。
    pub fn insert(&mut self, s: &str) {
        let composing = self.marked.is_some();
        let range = self.marked.take().unwrap_or(self.selection.range());
        let end = range.start + s.len();
        let kind = if s.contains('\n') || s.len() > 16 {
            EditKind::Other
        } else {
            EditKind::Insert
        };
        // IME 確定は変換中の編集と同じトランザクションにする
        self.apply_inner(range, s, kind, Selection::caret(end), composing);
        if composing {
            self.history.break_group();
        }
    }

    /// 任意範囲の置換（IME の確定や貼り付け、プラグインの Effect 適用）。
    pub fn replace_range(&mut self, range: Range<usize>, s: &str) {
        self.marked = None;
        let end = range.start + s.len();
        self.apply(range, s, EditKind::Other, Selection::caret(end));
    }

    /// IME の未確定文字列を設定する。`selected` は `s` 内の相対バイト範囲。
    pub fn set_marked_text(
        &mut self,
        range: Option<Range<usize>>,
        s: &str,
        selected: Option<Range<usize>>,
    ) {
        let range = range
            .or_else(|| self.marked.clone())
            .unwrap_or(self.selection.range());
        let start = range.start;
        // 未確定文字列は履歴にまとめて1回分として残したいので Insert 扱い
        let sel = match selected {
            Some(r) => Selection {
                anchor: start + r.start.min(s.len()),
                head: start + r.end.min(s.len()),
            },
            None => Selection::caret(start + s.len()),
        };
        let composing = self.marked.is_some();
        self.apply_inner(range, s, EditKind::Insert, sel, composing);
        self.marked = if s.is_empty() {
            None
        } else {
            Some(start..start + s.len())
        };
    }

    pub fn unmark(&mut self) {
        self.marked = None;
    }

    pub fn backspace(&mut self) {
        let sel = self.selection;
        if !sel.is_empty() {
            return self.delete_selection();
        }
        let rope = self.doc.text();
        let head = sel.head;
        if head == 0 {
            return;
        }
        // 行頭のリストマーカー直後での Backspace はマーカーを消す
        let line = text::line_of(rope, head);
        let start = text::line_start(rope, line);
        if let Some(prefix) = crate::markdown::list_prefix(&text::line_text(rope, line))
            && head == start + prefix.len()
        {
            return self.apply(start..head, "", EditKind::Other, Selection::caret(start));
        }
        let prev = text::prev_grapheme(rope, head);
        self.apply(prev..head, "", EditKind::Delete, Selection::caret(prev));
    }

    pub fn delete_forward(&mut self) {
        let sel = self.selection;
        if !sel.is_empty() {
            return self.delete_selection();
        }
        let next = text::next_grapheme(self.doc.text(), sel.head);
        self.apply(
            sel.head..next,
            "",
            EditKind::Delete,
            Selection::caret(sel.head),
        );
    }

    pub fn delete_word_back(&mut self) {
        if !self.selection.is_empty() {
            return self.delete_selection();
        }
        let head = self.selection.head;
        let start = text::prev_word_start(self.doc.text(), head);
        self.apply(start..head, "", EditKind::Other, Selection::caret(start));
    }

    pub fn delete_word_forward(&mut self) {
        if !self.selection.is_empty() {
            return self.delete_selection();
        }
        let head = self.selection.head;
        let end = text::next_word_end(self.doc.text(), head);
        self.apply(head..end, "", EditKind::Other, Selection::caret(head));
    }

    fn delete_selection(&mut self) {
        let r = self.selection.range();
        self.apply(r.clone(), "", EditKind::Other, Selection::caret(r.start));
    }

    /// 改行。リスト・引用の継続と、空項目での終了を行う。
    pub fn newline(&mut self) {
        let sel = self.selection.range();
        let rope = self.doc.text();
        let line = text::line_of(rope, sel.start);
        let start = text::line_start(rope, line);
        let line_str = text::line_text(rope, line);

        if let Some(prefix) = crate::markdown::continuation_prefix(&line_str) {
            let content_empty =
                line_str.len() == prefix.len() || line_str[prefix.len()..].trim().is_empty();
            if content_empty && sel.start == start + line_str.len() {
                // 空のリスト項目で Enter → マーカーを消してリスト終了
                let end = start + line_str.len();
                return self.apply(start..end, "", EditKind::Other, Selection::caret(start));
            }
            let next = crate::markdown::next_prefix(&prefix);
            let s = format!("\n{next}");
            let caret = sel.start + s.len();
            return self.apply(sel, &s, EditKind::Other, Selection::caret(caret));
        }
        let caret = sel.start + 1;
        self.apply(sel, "\n", EditKind::Other, Selection::caret(caret));
    }

    /// Tab: リスト行ならインデント、それ以外は空白4つを挿入。
    pub fn indent(&mut self) {
        let rope = self.doc.text();
        let line = text::line_of(rope, self.selection.head);
        let start = text::line_start(rope, line);
        let line_str = text::line_text(rope, line);
        if crate::markdown::list_prefix(&line_str).is_some() {
            let sel = self.selection;
            // 字下げする行より前にある端は動かさない
            let shift = |o: usize| if o >= start { o + 2 } else { o };
            let shifted = Selection {
                anchor: shift(sel.anchor),
                head: shift(sel.head),
            };
            return self.apply(start..start, "  ", EditKind::Other, shifted);
        }
        self.insert("    ");
    }

    /// Shift+Tab: 行頭の空白を最大2（タブ1）つ削る。
    pub fn outdent(&mut self) {
        let rope = self.doc.text();
        let line = text::line_of(rope, self.selection.head);
        let start = text::line_start(rope, line);
        let line_str = text::line_text(rope, line);
        let n = if line_str.starts_with('\t') {
            1
        } else {
            line_str.chars().take(2).take_while(|c| *c == ' ').count()
        };
        if n == 0 {
            return;
        }
        let sel = self.selection;
        let shift = |o: usize| {
            if o >= start + n {
                o - n
            } else if o >= start {
                start
            } else {
                o
            }
        };
        let new_sel = Selection {
            anchor: shift(sel.anchor),
            head: shift(sel.head),
        };
        self.apply(start..start + n, "", EditKind::Other, new_sel);
    }

    /// 選択範囲を `marker` で囲む／外す（太字 `**`、斜体 `*`、コード `` ` `` など）。
    pub fn toggle_wrap(&mut self, marker: &str) {
        let r = self.selection.range();
        let rope = self.doc.text();
        let m = marker.len();
        let len = rope.len_bytes();
        // すでに囲まれていれば外す
        let boundary = |o: usize| text::clamp_to_char_boundary(rope, o) == o;
        if r.start >= m && r.end + m <= len && boundary(r.start - m) && boundary(r.end + m) {
            let before = rope.byte_slice(r.start - m..r.start).to_string();
            let after = rope.byte_slice(r.end..r.end + m).to_string();
            if before == marker && after == marker {
                let inner = rope.byte_slice(r.clone()).to_string();
                let sel = Selection {
                    anchor: r.start - m,
                    head: r.end - m,
                };
                return self.apply(r.start - m..r.end + m, &inner, EditKind::Other, sel);
            }
        }
        let inner = rope.byte_slice(r.clone()).to_string();
        let s = format!("{marker}{inner}{marker}");
        let sel = Selection {
            anchor: r.start + m,
            head: r.end + m,
        };
        self.apply(r, &s, EditKind::Other, sel);
    }

    // ---- Undo/Redo ----

    pub fn undo(&mut self) -> bool {
        let Some(t) = self.history.pop_undo() else {
            return false;
        };
        for e in t.edits.iter().rev() {
            let inv = e.inverse();
            self.doc.replace(inv.range, &inv.new_text);
        }
        self.version += 1;
        self.marked = None;
        self.selection = Selection {
            anchor: t.selection_before.start,
            head: t.selection_before.end,
        };
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(t) = self.history.pop_redo() else {
            return false;
        };
        for e in &t.edits {
            self.doc.replace(e.range.clone(), &e.new_text);
        }
        self.version += 1;
        self.marked = None;
        self.selection = Selection::caret(t.selection_after.end);
        true
    }

    /// 外部から内容を丸ごと差し替える（ファイル読み込み）。履歴はリセット。
    /// version は増やし続ける（描画キャッシュが古い内容を使い回さないように）。
    pub fn reset(&mut self, text: &str) {
        let v = self.version + 1;
        *self = Self::new(text);
        self.version = v;
        self.saved_version = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed(s: &str, cursor: usize) -> EditorState {
        let mut e = EditorState::new(s);
        e.set_cursor(cursor, false);
        e
    }

    #[test]
    fn typing_and_undo_groups() {
        let mut e = EditorState::new("");
        for c in ["こ", "ん", "に"] {
            e.insert(c);
        }
        assert_eq!(e.text(), "こんに");
        assert!(e.is_dirty());
        e.undo();
        assert_eq!(e.text(), "");
        e.redo();
        assert_eq!(e.text(), "こんに");
        assert_eq!(e.cursor(), 9);
    }

    #[test]
    fn cursor_move_breaks_undo_group() {
        let mut e = EditorState::new("");
        e.insert("a");
        e.move_cursor(Motion::Left, false);
        e.move_cursor(Motion::Right, false);
        e.insert("b");
        e.undo();
        assert_eq!(e.text(), "a");
    }

    #[test]
    fn backspace_and_delete() {
        let mut e = ed("aあb", 4);
        e.backspace();
        assert_eq!(e.text(), "ab");
        assert_eq!(e.cursor(), 1);
        e.delete_forward();
        assert_eq!(e.text(), "a");
        e.backspace();
        e.backspace();
        assert_eq!(e.text(), "");
    }

    #[test]
    fn selection_replace() {
        let mut e = EditorState::new("hello world");
        e.set_cursor(0, false);
        e.set_cursor(5, true);
        assert_eq!(e.selected_text(), "hello");
        e.insert("bye");
        assert_eq!(e.text(), "bye world");
    }

    #[test]
    fn left_right_collapse_selection() {
        let mut e = EditorState::new("abcdef");
        e.set_selection(Selection { anchor: 1, head: 4 });
        e.move_cursor(Motion::Left, false);
        assert_eq!(e.selection(), Selection::caret(1));
        e.set_selection(Selection { anchor: 1, head: 4 });
        e.move_cursor(Motion::Right, false);
        assert_eq!(e.selection(), Selection::caret(4));
    }

    #[test]
    fn up_down_keep_char_column() {
        let mut e = ed("あいう\nab\nxyz", 6); // 「う」の前
        e.move_cursor(Motion::Down, false);
        assert_eq!(e.cursor(), 12); // "ab" の末尾（列が足りない）
        e.move_cursor(Motion::Down, false);
        assert_eq!(e.cursor(), 15); // "xyz" の2文字目の後ろ
        e.move_cursor(Motion::Up, false);
        e.move_cursor(Motion::Up, false);
        assert_eq!(e.cursor(), 6);
        e.move_cursor(Motion::Up, false);
        assert_eq!(e.cursor(), 0);
    }

    #[test]
    fn smart_home() {
        let mut e = ed("    code", 8);
        e.move_cursor(Motion::LineStart, false);
        assert_eq!(e.cursor(), 4);
        e.move_cursor(Motion::LineStart, false);
        assert_eq!(e.cursor(), 0);
    }

    #[test]
    fn newline_continues_and_ends_list() {
        let mut e = ed("- item", 6);
        e.newline();
        assert_eq!(e.text(), "- item\n- ");
        e.newline();
        assert_eq!(e.text(), "- item\n");
        assert_eq!(e.cursor(), 7);
    }

    #[test]
    fn newline_increments_ordered_and_keeps_task() {
        let mut e = ed("9. x", 4);
        e.newline();
        assert_eq!(e.text(), "9. x\n10. ");
        let mut e = ed("  - [x] done", 12);
        e.newline();
        assert_eq!(e.text(), "  - [x] done\n  - [ ] ");
        let mut e = ed("> quote", 7);
        e.newline();
        assert_eq!(e.text(), "> quote\n> ");
    }

    #[test]
    fn plain_newline() {
        let mut e = ed("ab", 1);
        e.newline();
        assert_eq!(e.text(), "a\nb");
        assert_eq!(e.cursor(), 2);
    }

    #[test]
    fn backspace_after_list_marker_removes_marker() {
        let mut e = ed("- ", 2);
        e.backspace();
        assert_eq!(e.text(), "");
    }

    #[test]
    fn indent_outdent_list() {
        let mut e = ed("- a", 3);
        e.indent();
        assert_eq!(e.text(), "  - a");
        assert_eq!(e.cursor(), 5);
        e.outdent();
        assert_eq!(e.text(), "- a");
        assert_eq!(e.cursor(), 3);
        let mut e = ed("x", 1);
        e.indent();
        assert_eq!(e.text(), "x    ");
    }

    #[test]
    fn toggle_bold() {
        let mut e = EditorState::new("abc");
        e.set_selection(Selection { anchor: 0, head: 3 });
        e.toggle_wrap("**");
        assert_eq!(e.text(), "**abc**");
        assert_eq!(e.selected_text(), "abc");
        e.toggle_wrap("**");
        assert_eq!(e.text(), "abc");
        assert_eq!(e.selected_text(), "abc");
    }

    #[test]
    fn ime_marked_text_flow() {
        let mut e = EditorState::new("x");
        e.set_cursor(1, false);
        e.set_marked_text(None, "k", None);
        e.set_marked_text(None, "か", None);
        assert_eq!(e.text(), "xか");
        assert_eq!(e.marked_range(), Some(1..4));
        e.set_marked_text(None, "漢字", Some(0..6));
        assert_eq!(e.selection().range(), 1..7);
        e.insert("漢字");
        assert_eq!(e.text(), "x漢字");
        assert_eq!(e.marked_range(), None);
        assert_eq!(e.cursor(), 7);
        // 確定までが1回の Undo で消える
        e.undo();
        assert_eq!(e.text(), "x");
    }

    #[test]
    fn ime_cancel_removes_marked() {
        let mut e = EditorState::new("");
        e.set_marked_text(None, "あ", None);
        e.set_marked_text(None, "", None);
        assert_eq!(e.text(), "");
        assert_eq!(e.marked_range(), None);
    }

    #[test]
    fn save_tracking() {
        let mut e = EditorState::new("a");
        assert!(!e.is_dirty());
        e.insert("b");
        e.mark_saved();
        assert!(!e.is_dirty());
        e.undo();
        assert!(e.is_dirty());
    }

    #[test]
    fn toggle_wrap_with_multibyte_neighbors() {
        // 「重要」の前後が多バイト文字でもパニックしない
        let s = "これは重要です";
        let start = s.find("重要").unwrap();
        let end = start + "重要".len();
        for marker in ["**", "*", "`"] {
            let mut e = EditorState::new(s);
            e.set_selection(Selection {
                anchor: start,
                head: end,
            });
            e.toggle_wrap(marker);
            assert_eq!(e.text(), format!("これは{marker}重要{marker}です"));
            assert_eq!(e.selected_text(), "重要");
            e.toggle_wrap(marker);
            assert_eq!(e.text(), s);
        }
    }

    #[test]
    fn indent_keeps_selection_on_other_line() {
        let mut e = EditorState::new("あいう\n- x");
        e.set_selection(Selection {
            anchor: 3,
            head: 14,
        });
        e.indent();
        assert_eq!(e.text(), "あいう\n  - x");
        assert_eq!(e.selected_text(), "いう\n  - x");
    }

    /// 日本語まじりの文書にランダムな操作をかけ、落ちないことと
    /// 選択が常に文字境界にあることを確かめる。
    #[test]
    fn random_operations_keep_char_boundaries() {
        let mut seed: u64 = 0x5eed;
        let mut rand = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as usize) % n.max(1)
        };
        let words = ["あ", "漢字", "a", "- ", "> ", "**", "\n", "1. ", "𝄞", "👨‍👩‍👧"];
        let mut e = EditorState::new("これは**重要**です\n- 項目\n> 引用");
        for _ in 0..3000 {
            let len = e.len();
            match rand(16) {
                0 => e.insert(words[rand(words.len())]),
                1 => e.backspace(),
                2 => e.delete_forward(),
                3 => e.newline(),
                4 => e.indent(),
                5 => e.outdent(),
                6 => e.toggle_wrap(["**", "*", "`"][rand(3)]),
                7 => {
                    e.undo();
                }
                8 => {
                    e.redo();
                }
                9 => e.set_cursor(rand(len + 1), rand(2) == 0),
                10 => e.move_cursor(
                    [
                        Motion::Left,
                        Motion::Right,
                        Motion::Up,
                        Motion::Down,
                        Motion::WordLeft,
                        Motion::WordRight,
                        Motion::LineStart,
                        Motion::LineEnd,
                    ][rand(8)],
                    rand(2) == 0,
                ),
                11 => e.set_marked_text(None, ["k", "か", "漢"][rand(3)], None),
                12 => e.unmark(),
                13 => e.delete_word_back(),
                14 => e.select_word_at(rand(len + 1)),
                _ => e.select_line_at(rand(len + 1)),
            }
            let text = e.text();
            let sel = e.selection();
            assert!(
                text.is_char_boundary(sel.anchor),
                "anchor {} in {:?}",
                sel.anchor,
                text
            );
            assert!(
                text.is_char_boundary(sel.head),
                "head {} in {:?}",
                sel.head,
                text
            );
            if let Some(m) = e.marked_range() {
                assert!(text.is_char_boundary(m.start) && text.is_char_boundary(m.end));
            }
            let _ = e.selected_text();
        }
    }

    #[test]
    fn reset_bumps_version_and_is_clean() {
        let mut e = EditorState::new("a");
        let v = e.version();
        e.reset("b");
        assert!(e.version() > v);
        assert!(!e.is_dirty());
        assert_eq!(e.text(), "b");
        assert!(!e.undo());
    }

    #[test]
    fn select_word_and_line() {
        let mut e = EditorState::new("foo bar\nbaz");
        e.select_word_at(5);
        assert_eq!(e.selected_text(), "bar");
        e.select_line_at(1);
        assert_eq!(e.selected_text(), "foo bar\n");
    }
}
