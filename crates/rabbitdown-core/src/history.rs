//! Undo/Redo 履歴。
//!
//! 1回の操作（トランザクション）は複数の編集を含みうる。連続した文字入力は
//! 1つのトランザクションにまとめる（`EditKind` が同じで位置が連続する場合）。

use std::ops::Range;

/// 単一の置換編集。`range` は適用前テキスト上のバイト範囲。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub old_text: String,
    pub new_text: String,
}

impl Edit {
    /// この編集を打ち消す編集（適用後テキストに対して有効）。
    pub fn inverse(&self) -> Edit {
        Edit {
            range: self.range.start..self.range.start + self.new_text.len(),
            old_text: self.new_text.clone(),
            new_text: self.old_text.clone(),
        }
    }
}

/// 履歴をまとめるための編集種別。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    /// 文字入力（連続入力はまとめる）
    Insert,
    /// Backspace/Delete（連続削除はまとめる）
    Delete,
    /// それ以外（貼り付け、改行、整形など。まとめない）
    Other,
}

#[derive(Debug, Clone)]
pub struct Transaction {
    pub edits: Vec<Edit>,
    pub selection_before: Range<usize>,
    pub selection_after: Range<usize>,
    kind: EditKind,
    /// 適用後のカーソル位置（連続入力判定用）
    end_offset: usize,
}

#[derive(Debug, Default, Clone)]
pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    /// false の間は次の編集を直前のトランザクションにまとめない
    can_merge: bool,
}

/// 履歴の上限（メモリ保護）
const MAX_UNDO: usize = 10_000;

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// 次の編集を新しいトランザクションとして記録させる（カーソル移動時など）。
    pub fn break_group(&mut self) {
        self.can_merge = false;
    }

    /// 編集を記録する。
    pub fn record(
        &mut self,
        edit: Edit,
        kind: EditKind,
        selection_before: Range<usize>,
        selection_after: Range<usize>,
    ) {
        self.redo.clear();
        let end_offset = selection_after.end;
        if self.can_merge
            && kind != EditKind::Other
            && let Some(last) = self.undo.last_mut()
        {
            let contiguous = match kind {
                EditKind::Insert => edit.range.start == last.end_offset,
                // Backspace は直前の削除位置の手前、Delete は同じ位置
                EditKind::Delete => {
                    edit.range.end == last.end_offset || edit.range.start == last.end_offset
                }
                EditKind::Other => false,
            };
            // 改行を含む入力では区切る（単語ではなく行単位で戻せるように）
            let newline = edit.new_text.contains('\n');
            if last.kind == kind && contiguous && !newline {
                last.edits.push(edit);
                last.selection_after = selection_after;
                last.end_offset = end_offset;
                return;
            }
        }
        self.undo.push(Transaction {
            edits: vec![edit],
            selection_before,
            selection_after,
            kind,
            end_offset,
        });
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.can_merge = kind != EditKind::Other;
    }

    /// 直前のトランザクションに無条件でまとめる（なければ新規）。
    pub fn record_merged(&mut self, edit: Edit, selection_after: Range<usize>) {
        self.redo.clear();
        if let Some(last) = self.undo.last_mut() {
            last.end_offset = selection_after.end;
            last.selection_after = selection_after;
            last.edits.push(edit);
        } else {
            let before = edit.range.clone();
            self.record(edit, EditKind::Other, before, selection_after);
        }
    }

    /// 取り消すトランザクションを取り出す（呼び出し側が逆順に inverse を適用する）。
    pub fn pop_undo(&mut self) -> Option<Transaction> {
        let t = self.undo.pop()?;
        self.redo.push(t.clone());
        self.can_merge = false;
        Some(t)
    }

    pub fn pop_redo(&mut self) -> Option<Transaction> {
        let t = self.redo.pop()?;
        self.undo.push(t.clone());
        self.can_merge = false;
        Some(t)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ins(at: usize, s: &str) -> Edit {
        Edit {
            range: at..at,
            old_text: String::new(),
            new_text: s.into(),
        }
    }

    #[test]
    fn merges_contiguous_typing() {
        let mut h = History::new();
        h.record(ins(0, "a"), EditKind::Insert, 0..0, 1..1);
        h.record(ins(1, "b"), EditKind::Insert, 1..1, 2..2);
        assert_eq!(h.pop_undo().unwrap().edits.len(), 2);
        assert!(!h.can_undo());
    }

    #[test]
    fn break_group_splits() {
        let mut h = History::new();
        h.record(ins(0, "a"), EditKind::Insert, 0..0, 1..1);
        h.break_group();
        h.record(ins(1, "b"), EditKind::Insert, 1..1, 2..2);
        assert_eq!(h.pop_undo().unwrap().edits.len(), 1);
        assert!(h.can_undo());
    }

    #[test]
    fn other_kind_never_merges_and_new_edit_clears_redo() {
        let mut h = History::new();
        h.record(ins(0, "a"), EditKind::Other, 0..0, 1..1);
        h.record(ins(1, "b"), EditKind::Other, 1..1, 2..2);
        assert!(h.pop_undo().is_some());
        assert!(h.can_redo());
        h.record(ins(1, "c"), EditKind::Insert, 1..1, 2..2);
        assert!(!h.can_redo());
    }

    #[test]
    fn inverse_restores() {
        let e = Edit {
            range: 2..5,
            old_text: "abc".into(),
            new_text: "XY".into(),
        };
        let inv = e.inverse();
        assert_eq!(inv.range, 2..4);
        assert_eq!(inv.new_text, "abc");
    }
}
