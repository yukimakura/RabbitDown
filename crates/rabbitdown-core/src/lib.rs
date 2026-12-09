//! RabbitDown のドキュメントモデル。
//!
//! GPUI に依存しない層。テキストは `ropey::Rope` で保持し、Markdown を
//! トップレベルのブロック単位に分割する。エディタはこの単位で
//! 「カーソルのあるブロックだけ生テキスト、他はレンダリング」を行う。
//! プラグインからも UI を介さずこの層を参照できるようにする。

pub mod editor;
pub mod file;
pub mod history;
pub mod markdown;
pub mod text;

pub use editor::{EditorState, Motion, Selection};

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag};
pub use ropey::Rope;

/// トップレベルブロックの種類。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    Heading(u8),
    Paragraph,
    CodeBlock,
    BlockQuote,
    List,
    Table,
    ThematicBreak,
    Html,
    Other,
}

/// ソース中のバイト範囲を持つトップレベルブロック。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub range: Range<usize>,
}

/// 編集中のドキュメント。
#[derive(Debug, Default, Clone)]
pub struct Document {
    text: Rope,
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(text: &str) -> Self {
        Self {
            text: Rope::from_str(text),
        }
    }

    pub fn text(&self) -> &Rope {
        &self.text
    }

    /// バイトオフセット範囲を置換する。
    pub fn replace(&mut self, range: Range<usize>, new_text: &str) {
        let start = self.text.byte_to_char(range.start);
        let end = self.text.byte_to_char(range.end);
        self.text.remove(start..end);
        self.text.insert(start, new_text);
    }

    /// トップレベルブロックに分割する。
    ///
    /// TODO: 現状は全文パース。編集範囲周辺のみの差分再パースに置き換える。
    pub fn blocks(&self) -> Vec<Block> {
        split_blocks(&self.text.to_string())
    }
}

/// Markdown ソースをトップレベルブロックに分割する。
pub fn split_blocks(src: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut depth = 0usize;
    let mut current: Option<(BlockKind, usize)> = None;

    for (event, range) in Parser::new_ext(src, Options::all()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    current = Some((kind_of(&tag), range.start));
                }
                depth += 1;
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if depth == 0
                    && let Some((kind, start)) = current.take()
                {
                    blocks.push(Block {
                        kind,
                        range: start..range.end,
                    });
                }
            }
            Event::Rule if depth == 0 => blocks.push(Block {
                kind: BlockKind::ThematicBreak,
                range,
            }),
            Event::Html(_) if depth == 0 => blocks.push(Block {
                kind: BlockKind::Html,
                range,
            }),
            _ => {}
        }
    }
    blocks
}

fn kind_of(tag: &Tag) -> BlockKind {
    match tag {
        Tag::Heading { level, .. } => BlockKind::Heading(*level as u8),
        Tag::Paragraph => BlockKind::Paragraph,
        Tag::CodeBlock(_) => BlockKind::CodeBlock,
        Tag::BlockQuote(_) => BlockKind::BlockQuote,
        Tag::List(_) => BlockKind::List,
        Tag::Table(_) => BlockKind::Table,
        Tag::HtmlBlock => BlockKind::Html,
        _ => BlockKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_top_level_blocks() {
        let src = "# 見出し\n\n本文です。\n\n- a\n- b\n\n```rs\nfn x() {}\n```\n\n---\n";
        let kinds: Vec<_> = split_blocks(src).into_iter().map(|b| b.kind).collect();
        assert_eq!(
            kinds,
            vec![
                BlockKind::Heading(1),
                BlockKind::Paragraph,
                BlockKind::List,
                BlockKind::CodeBlock,
                BlockKind::ThematicBreak,
            ]
        );
    }

    #[test]
    fn block_ranges_slice_source() {
        let src = "# 見出し\n\n本文\n";
        let blocks = split_blocks(src);
        assert_eq!(&src[blocks[0].range.clone()].trim_end(), &"# 見出し");
        assert_eq!(&src[blocks[1].range.clone()].trim_end(), &"本文");
    }

    #[test]
    fn replace_uses_byte_offsets_with_multibyte() {
        let mut doc = Document::from_str("あいう");
        doc.replace(3..6, "XY"); // 「い」を置換
        assert_eq!(doc.text().to_string(), "あXYう");
    }
}
