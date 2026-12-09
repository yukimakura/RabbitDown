//! Markdown の行単位解析と、ライブプレビュー表示のための変換。
//!
//! - [`analyze`] はソース全体を pulldown-cmark で解析し、行ごとに
//!   種類・インライン装飾・隠す記号（`**` や `# ` など）を求める。
//! - [`display_line`] は1行を「編集中（生テキスト＋記号を薄く）」または
//!   「表示（記号を隠して整形）」に変換し、ソース⇔表示の位置対応を持つ。

use std::ops::Range;
use std::rc::Rc;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

// ---------------------------------------------------------------------------
// 行頭プレフィックス（リスト・引用）の判定。編集コマンドからも使う。
// ---------------------------------------------------------------------------

/// リスト項目の行頭プレフィックス（インデント・マーカー・空白・タスク箱）を返す。
pub fn list_prefix(line: &str) -> Option<String> {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line[indent..];
    let marker_len = if rest.starts_with(['-', '*', '+']) {
        1
    } else {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || digits > 9 {
            return None;
        }
        match rest.as_bytes().get(digits) {
            Some(b'.') | Some(b')') => digits + 1,
            _ => return None,
        }
    };
    let after = &rest[marker_len..];
    // マーカーの後ろは空白1つ以上（行末ならマーカーのみの項目として扱わない）
    let spaces = after.len() - after.trim_start_matches(' ').len();
    if spaces == 0 {
        return None;
    }
    let mut len = indent + marker_len + spaces;
    let tail = &line[len..];
    if tail.len() >= 3
        && (tail.starts_with("[ ]") || tail.starts_with("[x]") || tail.starts_with("[X]"))
    {
        let after_box = &tail[3..];
        let sp = after_box.len() - after_box.trim_start_matches(' ').len();
        if sp > 0 {
            len += 3 + sp;
        }
    }
    Some(line[..len].to_string())
}

/// 引用の行頭プレフィックス（`> ` の繰り返し）を返す。
pub fn quote_prefix(line: &str) -> Option<String> {
    let mut len = 0;
    let bytes = line.as_bytes();
    let mut found = false;
    loop {
        let mut i = len;
        while i < bytes.len() && bytes[i] == b' ' && i - len < 3 {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'>' {
            i += 1;
            if i < bytes.len() && bytes[i] == b' ' {
                i += 1;
            }
            len = i;
            found = true;
        } else {
            break;
        }
    }
    found.then(|| line[..len].to_string())
}

/// Enter で継続すべきプレフィックス（引用＋リスト）。
pub fn continuation_prefix(line: &str) -> Option<String> {
    let q = quote_prefix(line).unwrap_or_default();
    let rest = &line[q.len()..];
    match list_prefix(rest) {
        Some(l) => Some(q + &l),
        None if !q.is_empty() => Some(q),
        None => None,
    }
}

/// 継続行用のプレフィックス（番号を+1、タスクは未完了に）。
pub fn next_prefix(prefix: &str) -> String {
    let q = quote_prefix(prefix).unwrap_or_default();
    let rest = &prefix[q.len()..];
    if rest.is_empty() {
        return q;
    }
    let indent = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let body = &rest[indent..];
    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    let mut out = String::with_capacity(prefix.len() + 1);
    out.push_str(&q);
    out.push_str(&rest[..indent]);
    let after_marker = if digits > 0 {
        let n: u64 = body[..digits].parse().unwrap_or(0);
        out.push_str(&(n + 1).to_string());
        &body[digits..]
    } else {
        body
    };
    out.push_str(&after_marker.replace("[x]", "[ ]").replace("[X]", "[ ]"));
    out
}

// ---------------------------------------------------------------------------
// 行解析
// ---------------------------------------------------------------------------

/// インライン装飾のフラグ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: bool,
    /// Markdown 記号（編集中に薄く表示する）
    pub markup: bool,
}

impl InlineStyle {
    fn merge(&mut self, o: InlineStyle) {
        self.bold |= o.bold;
        self.italic |= o.italic;
        self.strike |= o.strike;
        self.code |= o.code;
        self.link |= o.link;
        self.markup |= o.markup;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineKind {
    Blank,
    Paragraph,
    Heading(u8),
    /// Setext 見出しの下線（`===` / `---`）
    SetextUnderline,
    /// リスト項目の先頭行
    ListItem {
        ordered: bool,
        task: Option<bool>,
    },
    CodeFence,
    Code,
    Rule,
    /// 表の行（`header` は見出し行）
    Table {
        header: bool,
    },
    /// 表の区切り行（`|---|---|`）
    TableDelimiter,
    Html,
}

/// 1行分の解析結果。オフセットはすべてソース全体のバイトオフセット。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineInfo {
    /// 改行を含まない行の範囲
    pub range: Range<usize>,
    pub kind: LineKind,
    /// 引用の深さ
    pub quote_depth: u8,
    /// リストの深さ（ネスト）
    pub list_depth: u8,
    /// まとめて編集表示にするブロックのID（コードブロック・表）
    pub group: Option<usize>,
    /// インライン装飾
    pub spans: Vec<(Range<usize>, InlineStyle)>,
    /// 表示時に隠す範囲
    pub hidden: Vec<Range<usize>>,
    /// 表示時に置き換える範囲（リストマーカー → •、タスク箱 → □ など）
    pub replace: Vec<(Range<usize>, String)>,
    /// 表のセルの内容範囲（前後の空白と `|` を除く）
    pub cells: Vec<Range<usize>>,
    /// リンク（ソース上の範囲, リンク先）
    pub links: Vec<(Range<usize>, String)>,
    /// 行全体が画像だけの場合（ソース上の範囲, 画像のパスまたはURL）
    pub image: Option<(Range<usize>, String)>,
}

fn line_ranges(src: &str) -> Vec<Range<usize>> {
    let mut v = Vec::new();
    let mut start = 0;
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            let mut end = i;
            if end > start && src.as_bytes()[end - 1] == b'\r' {
                end -= 1;
            }
            v.push(start..end);
            start = i + 1;
        }
    }
    v.push(start..src.len());
    v
}

struct Container {
    tag: Tag<'static>,
    range: Range<usize>,
    first_child: Option<usize>,
    last_child_end: usize,
}

/// ソース全体を行ごとに解析する（キャッシュなし）。編集中は [`Analyzer`] を使う。
pub fn analyze(src: &str) -> Vec<LineInfo> {
    let ranges = line_ranges(src);
    let mut lines: Vec<LineInfo> = ranges
        .iter()
        .map(|r| LineInfo {
            range: r.clone(),
            kind: if src[r.clone()].trim().is_empty() {
                LineKind::Blank
            } else {
                LineKind::Paragraph
            },
            quote_depth: 0,
            list_depth: 0,
            group: None,
            spans: Vec::new(),
            hidden: Vec::new(),
            replace: Vec::new(),
            cells: Vec::new(),
            links: Vec::new(),
            image: None,
        })
        .collect();
    let starts: Vec<usize> = ranges.iter().map(|r| r.start).collect();
    let line_of = |off: usize| match starts.binary_search(&off) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    };
    // range.end は直後の改行を含むことがあるので、最後の文字の行を求める
    let lines_in = |r: &Range<usize>| {
        let first = line_of(r.start);
        let last = line_of(r.end.saturating_sub(1).max(r.start));
        first..last + 1
    };

    let mut group_id = 0usize;
    let mut list_depth = 0u8;
    let mut stack: Vec<Container> = Vec::new();

    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    for (event, r) in Parser::new_ext(src, opts).into_offset_iter() {
        // 子要素の範囲を親コンテナに記録（区切り記号を求めるため）
        if !matches!(event, Event::End(_)) {
            for c in stack.iter_mut() {
                c.first_child.get_or_insert(r.start);
                c.last_child_end = c.last_child_end.max(r.end);
            }
        }
        match event {
            Event::Start(tag) => {
                match &tag {
                    Tag::Heading { level, .. } => {
                        let lr = lines_in(&r);
                        let n = lr.len();
                        for (k, i) in lr.enumerate() {
                            lines[i].kind = if n > 1 && k == n - 1 {
                                LineKind::SetextUnderline
                            } else {
                                LineKind::Heading(*level as u8)
                            };
                        }
                    }
                    Tag::CodeBlock(kind) => {
                        let lr = lines_in(&r);
                        let fenced = matches!(kind, CodeBlockKind::Fenced(_));
                        let (first, last) = (lr.start, lr.end - 1);
                        for i in lr {
                            let is_fence = fenced
                                && (i == first
                                    || (i == last && is_fence_line(&src[lines[i].range.clone()])));
                            lines[i].kind = if is_fence {
                                LineKind::CodeFence
                            } else {
                                LineKind::Code
                            };
                            lines[i].group = Some(group_id);
                        }
                        group_id += 1;
                    }
                    Tag::Table(_) => {
                        let lr = lines_in(&r);
                        let first = lr.start;
                        for i in lr {
                            let line_range = lines[i].range.clone();
                            let line_str = &src[line_range.clone()];
                            lines[i].kind = if i == first + 1 {
                                LineKind::TableDelimiter
                            } else {
                                LineKind::Table { header: i == first }
                            };
                            lines[i].group = Some(group_id);
                            if i != first + 1 {
                                let cells = table_cells(line_str);
                                // セル以外（`|` と余白）は表示時に隠す
                                let mut prev = 0;
                                for c in &cells {
                                    if c.start > prev {
                                        lines[i].hidden.push(
                                            line_range.start + prev..line_range.start + c.start,
                                        );
                                    }
                                    prev = c.end;
                                }
                                if prev < line_str.len() {
                                    lines[i]
                                        .hidden
                                        .push(line_range.start + prev..line_range.end);
                                }
                                lines[i].cells = cells
                                    .into_iter()
                                    .map(|c| line_range.start + c.start..line_range.start + c.end)
                                    .collect();
                            }
                        }
                        group_id += 1;
                    }
                    Tag::HtmlBlock => {
                        for i in lines_in(&r) {
                            lines[i].kind = LineKind::Html;
                        }
                    }
                    Tag::BlockQuote(_) => {
                        for i in lines_in(&r) {
                            lines[i].quote_depth += 1;
                        }
                    }
                    Tag::List(_) => list_depth += 1,
                    Tag::Item => {
                        let i = line_of(r.start);
                        let ordered = src[r.start..]
                            .trim_start()
                            .starts_with(|c: char| c.is_ascii_digit());
                        lines[i].kind = LineKind::ListItem {
                            ordered,
                            task: None,
                        };
                        for j in lines_in(&r) {
                            lines[j].list_depth = list_depth;
                        }
                        // マーカー（"- " / "1. "）の範囲
                        let line_str = &src[lines[i].range.clone()];
                        let q = quote_prefix(line_str).map(|s| s.len()).unwrap_or(0);
                        if let Some(p) = list_prefix(&line_str[q..]) {
                            let base = lines[i].range.start + q;
                            let indent = p.len() - p.trim_start_matches([' ', '\t']).len();
                            let marker_end = p.find('[').unwrap_or(p.len());
                            let marker = base + indent..base + marker_end;
                            if !ordered {
                                lines[i].replace.push((marker, "• ".into()));
                            } else {
                                lines[i].spans.push((
                                    marker,
                                    InlineStyle {
                                        markup: true,
                                        ..Default::default()
                                    },
                                ));
                            }
                        }
                    }
                    _ => {}
                }
                if is_inline_container(&tag) || matches!(tag, Tag::Heading { .. }) {
                    stack.push(Container {
                        tag: tag.into_static(),
                        range: r.clone(),
                        first_child: None,
                        last_child_end: r.start,
                    });
                }
            }
            Event::End(end) => {
                if let TagEnd::List(_) = end {
                    list_depth = list_depth.saturating_sub(1)
                }
                let closes_container = matches!(
                    end,
                    TagEnd::Strong
                        | TagEnd::Emphasis
                        | TagEnd::Strikethrough
                        | TagEnd::Link
                        | TagEnd::Image
                        | TagEnd::Heading(_)
                );
                if closes_container && let Some(c) = stack.pop() {
                    finish_container(src, &c, &mut lines, &line_of);
                }
            }
            Event::Code(_) => {
                let s = &src[r.clone()];
                let ticks = s.bytes().take_while(|b| *b == b'`').count();
                let trailing = s.bytes().rev().take_while(|b| *b == b'`').count();
                if ticks > 0 && trailing > 0 && ticks + trailing <= s.len() {
                    let inner = r.start + ticks..r.end - trailing;
                    add_span(
                        &mut lines,
                        &line_of,
                        inner,
                        InlineStyle {
                            code: true,
                            ..Default::default()
                        },
                    );
                    add_hidden(&mut lines, &line_of, r.start..r.start + ticks);
                    add_hidden(&mut lines, &line_of, r.end - trailing..r.end);
                }
            }
            Event::TaskListMarker(checked) => {
                let i = line_of(r.start);
                if let LineKind::ListItem { ordered, .. } = lines[i].kind {
                    lines[i].kind = LineKind::ListItem {
                        ordered,
                        task: Some(checked),
                    };
                }
                // 同梱フォント（Noto Sans JP）にある記号を使う
                let sym = if checked { "■" } else { "□" };
                lines[i].replace.push((r.clone(), sym.into()));
            }
            Event::Rule => {
                let i = line_of(r.start);
                lines[i].kind = LineKind::Rule;
            }
            _ => {}
        }
    }

    // 引用記号を隠す
    for line in lines.iter_mut() {
        if line.quote_depth > 0
            && let Some(p) = quote_prefix(&src[line.range.clone()])
        {
            let r = line.range.start..line.range.start + p.len();
            line.hidden.push(r);
        }
        // 見出し記号は行内で求め直す（コンテナ情報だけでは空見出しを扱えないため）
        if let LineKind::Heading(_) = line.kind {
            let s = &src[line.range.clone()];
            let indent = s.len() - s.trim_start_matches(' ').len();
            let hashes = s[indent..].bytes().take_while(|b| *b == b'#').count();
            if hashes > 0 {
                let after = &s[indent + hashes..];
                let sp = after.len() - after.trim_start_matches([' ', '\t']).len();
                let r = line.range.start..line.range.start + indent + hashes + sp;
                if !line.hidden.contains(&r) {
                    line.hidden.push(r);
                }
            }
        }
        line.hidden.sort_by_key(|r| (r.start, r.end));
        line.hidden.dedup();
    }
    lines
}

/// 表の行をセルの内容範囲（行内の相対バイト）に分割する。
/// 先頭・末尾の `|` は省略可。`\|` はセル区切りとみなさない。空セルは空範囲。
pub fn table_cells(line: &str) -> Vec<Range<usize>> {
    let bytes = line.as_bytes();
    let mut seps = Vec::new();
    let mut i = 0;
    let mut in_code = false;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'`' => in_code = !in_code,
            b'|' if !in_code => seps.push(i),
            _ => {}
        }
        i += 1;
    }
    let trimmed_start = line.len() - line.trim_start().len();
    let trimmed_end = line.trim_end().len();
    let leading = seps.first() == Some(&trimmed_start);
    let trailing =
        seps.len() > usize::from(leading) && seps.last() == Some(&(trimmed_end.saturating_sub(1)));
    let mut bounds = Vec::new();
    let mut start = if leading { trimmed_start + 1 } else { 0 };
    let inner: Vec<usize> = seps
        .iter()
        .copied()
        .skip(usize::from(leading))
        .take(seps.len() - usize::from(leading) - usize::from(trailing))
        .collect();
    for sep in inner {
        bounds.push(start..sep);
        start = sep + 1;
    }
    let end = if trailing {
        trimmed_end - 1
    } else {
        line.len()
    };
    bounds.push(start..end.max(start));
    bounds
        .into_iter()
        .map(|r| {
            let cell = &line[r.clone()];
            let ls = cell.len() - cell.trim_start().len();
            let content = cell.trim();
            r.start + ls..r.start + ls + content.len()
        })
        .collect()
}

fn is_fence_line(s: &str) -> bool {
    let t = s.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

fn is_inline_container(tag: &Tag) -> bool {
    matches!(
        tag,
        Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
    )
}

fn finish_container(
    src: &str,
    c: &Container,
    lines: &mut [LineInfo],
    line_of: &dyn Fn(usize) -> usize,
) {
    let (first, last) = match c.first_child {
        Some(f) => (f, c.last_child_end.min(c.range.end)),
        None => (c.range.start, c.range.start),
    };
    let style = match c.tag {
        Tag::Strong => InlineStyle {
            bold: true,
            ..Default::default()
        },
        Tag::Emphasis => InlineStyle {
            italic: true,
            ..Default::default()
        },
        Tag::Strikethrough => InlineStyle {
            strike: true,
            ..Default::default()
        },
        Tag::Link { ref dest_url, .. } => {
            let i = line_of(c.range.start);
            let r = c.range.start..c.range.end.min(lines[i].range.end);
            lines[i].links.push((r, dest_url.to_string()));
            InlineStyle {
                link: true,
                ..Default::default()
            }
        }
        Tag::Image { ref dest_url, .. } => {
            let i = line_of(c.range.start);
            let line = &src[lines[i].range.clone()];
            if line.trim() == src[c.range.clone()].trim() {
                lines[i].image = Some((c.range.clone(), dest_url.to_string()));
            }
            return;
        }
        Tag::Heading { .. } => {
            // 閉じの `##` を隠す（開始側の `# ` は analyze の後段で処理）
            if c.first_child.is_some() {
                let tail = &src[last..c.range.end.min(src.len())];
                if tail.trim().starts_with('#') {
                    let end = last + tail.trim_end().len();
                    add_hidden(lines, line_of, last..end);
                }
            }
            return;
        }
        _ => return,
    };
    if first > last {
        return;
    }
    add_span(lines, line_of, first..last, style);
    add_hidden(lines, line_of, c.range.start..first);
    add_hidden(lines, line_of, last..c.range.end);
}

/// 範囲を行ごとに分割して処理する。
fn for_each_line_part(
    lines: &mut [LineInfo],
    line_of: &dyn Fn(usize) -> usize,
    r: Range<usize>,
    mut f: impl FnMut(&mut LineInfo, Range<usize>),
) {
    if r.start >= r.end {
        return;
    }
    let first = line_of(r.start);
    let last = line_of(r.end - 1);
    for line in &mut lines[first..=last] {
        let s = r.start.max(line.range.start);
        let e = r.end.min(line.range.end);
        if s < e {
            f(line, s..e);
        }
    }
}

fn add_span(
    lines: &mut [LineInfo],
    line_of: &dyn Fn(usize) -> usize,
    r: Range<usize>,
    style: InlineStyle,
) {
    for_each_line_part(lines, line_of, r, |l, part| l.spans.push((part, style)));
}

fn add_hidden(lines: &mut [LineInfo], line_of: &dyn Fn(usize) -> usize, r: Range<usize>) {
    for_each_line_part(lines, line_of, r, |l, part| l.hidden.push(part));
}

/// 選択範囲を含む行（コードブロック・表はブロック全体）を「編集中」とする。
pub fn active_lines(lines: &[LineInfo], selection: Range<usize>) -> Range<usize> {
    if lines.is_empty() {
        return 0..0;
    }
    let find = |off: usize| {
        lines
            .partition_point(|l| l.range.start <= off)
            .saturating_sub(1)
    };
    let mut first = find(selection.start);
    let mut last = find(selection.end);
    if let Some(g) = lines[first].group {
        while first > 0 && lines[first - 1].group == Some(g) {
            first -= 1;
        }
    }
    if let Some(g) = lines[last].group {
        while last + 1 < lines.len() && lines[last + 1].group == Some(g) {
            last += 1;
        }
    }
    first..last + 1
}

// ---------------------------------------------------------------------------
// 表示変換
// ---------------------------------------------------------------------------

/// ソースと表示の対応区間。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// 行内のソース範囲（行頭からの相対バイト）
    pub src: Range<usize>,
    /// 表示テキスト内の範囲
    pub disp: Range<usize>,
}

/// 1行分の表示データ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayLine {
    pub text: String,
    /// (長さ, スタイル) の連続。合計は `text.len()`
    pub runs: Vec<(usize, InlineStyle)>,
    pub segments: Vec<Segment>,
    pub kind: LineKind,
    pub quote_depth: u8,
    pub active: bool,
}

impl DisplayLine {
    /// 行内ソースオフセット → 表示オフセット。隠れた位置は直後の表示位置へ。
    pub fn to_display(&self, src: usize) -> usize {
        for seg in &self.segments {
            if src < seg.src.start {
                return seg.disp.start;
            }
            if src <= seg.src.end {
                let same_len = seg.src.len() == seg.disp.len();
                return if same_len {
                    seg.disp.start + (src - seg.src.start)
                } else if src == seg.src.start {
                    seg.disp.start
                } else {
                    seg.disp.end
                };
            }
        }
        self.text.len()
    }

    /// 表示オフセット → 行内ソースオフセット。
    pub fn to_source(&self, disp: usize) -> usize {
        let mut last_src_end = 0;
        for seg in &self.segments {
            if disp < seg.disp.start {
                return seg.src.start;
            }
            if disp <= seg.disp.end {
                let same_len = seg.src.len() == seg.disp.len();
                return if same_len {
                    seg.src.start + (disp - seg.disp.start)
                } else if disp == seg.disp.start {
                    seg.src.start
                } else {
                    seg.src.end
                };
            }
            last_src_end = seg.src.end;
        }
        last_src_end
    }
}

/// 1行を表示用に変換する。`src` はソース全体。
pub fn display_line(src: &str, info: &LineInfo, active: bool) -> DisplayLine {
    let base = info.range.start;
    let line = &src[info.range.clone()];
    let len = line.len();

    // バイトごとのスタイル境界を作るため、区切り点を集める
    let style_at = |pos: usize| {
        let abs = base + pos;
        let mut st = InlineStyle::default();
        for (r, s) in &info.spans {
            if r.start <= abs && abs < r.end {
                st.merge(*s);
            }
        }
        if active && info.hidden.iter().any(|r| r.start <= abs && abs < r.end) {
            st.markup = true;
        }
        st
    };

    let mut cuts: Vec<usize> = vec![0, len];
    for (r, _) in &info.spans {
        cuts.push(r.start.saturating_sub(base).min(len));
        cuts.push(r.end.saturating_sub(base).min(len));
    }
    for r in &info.hidden {
        cuts.push(r.start.saturating_sub(base).min(len));
        cuts.push(r.end.saturating_sub(base).min(len));
    }
    for (r, _) in &info.replace {
        cuts.push(r.start.saturating_sub(base).min(len));
        cuts.push(r.end.saturating_sub(base).min(len));
    }
    cuts.sort_unstable();
    cuts.dedup();

    let whole_line_hidden = !active
        && matches!(
            info.kind,
            LineKind::CodeFence
                | LineKind::Rule
                | LineKind::SetextUnderline
                | LineKind::TableDelimiter
        );

    let mut text = String::with_capacity(len);
    let mut runs: Vec<(usize, InlineStyle)> = Vec::new();
    let mut segments: Vec<Segment> = Vec::new();
    let push_run = |runs: &mut Vec<(usize, InlineStyle)>, n: usize, st: InlineStyle| {
        if n == 0 {
            return;
        }
        if let Some(last) = runs.last_mut()
            && last.1 == st
        {
            last.0 += n;
            return;
        }
        runs.push((n, st));
    };

    for w in cuts.windows(2) {
        let (s, e) = (w[0], w[1]);
        if s >= e {
            continue;
        }
        let abs = base + s..base + e;
        let disp_start = text.len();
        let st = style_at(s);
        if whole_line_hidden {
            segments.push(Segment {
                src: s..e,
                disp: disp_start..disp_start,
            });
            continue;
        }
        if !active {
            if let Some((_, rep)) = info
                .replace
                .iter()
                .find(|(r, _)| r.start <= abs.start && abs.end <= r.end)
            {
                // 置換範囲の先頭区間でだけ置換文字列を出す
                let is_first = info.replace.iter().any(|(r, _)| r.start == abs.start);
                if is_first {
                    text.push_str(rep);
                    push_run(&mut runs, rep.len(), InlineStyle::default());
                }
                segments.push(Segment {
                    src: s..e,
                    disp: disp_start..text.len(),
                });
                continue;
            }
            if info
                .hidden
                .iter()
                .any(|r| r.start <= abs.start && abs.end <= r.end)
            {
                segments.push(Segment {
                    src: s..e,
                    disp: disp_start..disp_start,
                });
                continue;
            }
        }
        text.push_str(&line[s..e]);
        push_run(&mut runs, e - s, st);
        segments.push(Segment {
            src: s..e,
            disp: disp_start..text.len(),
        });
    }

    DisplayLine {
        text,
        runs,
        segments,
        kind: info.kind,
        quote_depth: info.quote_depth,
        active,
    }
}

/// 解析の単位（チャンク）に分割する。
///
/// フェンスの外にある空行で区切る。ただし次の行が字下げされている場合
/// （リストの継続・ネスト、インデントコード）は区切らない。
/// 返す範囲は改行を含み、連結するとソース全体になる。
pub fn split_chunks(src: &str) -> Vec<Range<usize>> {
    split_chunks_from(src, 0, |_| false).0
}

/// `start`（チャンク先頭）から区切りを求める。区切り位置 `p` で `stop(p)` が
/// true になったらそこで打ち切り、(求めたチャンク, 打ち切り位置) を返す。
/// 打ち切らなければ末尾までのチャンクと `src.len()` を返す。
fn split_chunks_from(
    src: &str,
    start: usize,
    stop: impl Fn(usize) -> bool,
) -> (Vec<Range<usize>>, usize) {
    let mut chunks = Vec::new();
    let mut chunk_start = start;
    let mut fence: Option<(u8, usize)> = None;
    let mut prev_blank = false;
    let mut pos = start;
    let bytes = src.as_bytes();
    while pos < src.len() {
        let end = memchr_newline(bytes, pos);
        let line = &src[pos..end];
        let trimmed = line.trim_start_matches(' ');
        let indent = line.len() - trimmed.len();
        let blank = line.trim().is_empty();

        if prev_blank
            && !blank
            && fence.is_none()
            && indent == 0
            && !line.starts_with('\t')
            && pos > chunk_start
        {
            chunks.push(chunk_start..pos);
            chunk_start = pos;
            if stop(pos) {
                return (chunks, pos);
            }
        }

        // フェンスの開閉を追跡
        if indent < 4 {
            let tb = trimmed.as_bytes();
            if let Some(&c) = tb.first()
                && (c == b'`' || c == b'~')
            {
                let n = tb.iter().take_while(|&&b| b == c).count();
                if n >= 3 {
                    match fence {
                        None => fence = Some((c, n)),
                        Some((fc, fnum))
                            if fc == c && n >= fnum && trimmed[n..].trim().is_empty() =>
                        {
                            fence = None
                        }
                        _ => {}
                    }
                }
            }
        }
        prev_blank = blank && fence.is_none();
        pos = if end < src.len() { end + 1 } else { src.len() };
    }
    chunks.push(chunk_start..src.len());
    (chunks, src.len())
}

fn memchr_newline(bytes: &[u8], from: usize) -> usize {
    bytes[from..]
        .iter()
        .position(|&b| b == b'\n')
        .map(|i| from + i)
        .unwrap_or(bytes.len())
}

/// 直前の解析で行配列がどう変わったか。`start` 行から `removed` 行が
/// `inserted` 行に置き換わり、それより後ろの行は位置がずれただけ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineChange {
    pub start: usize,
    pub removed: usize,
    pub inserted: usize,
}

/// チャンク単位で差分解析する解析器。
///
/// 前回のソースとの共通する先頭・末尾を比べて変更範囲を求め、その周辺の
/// チャンクだけを区切り直して再解析する。後ろのチャンクは位置のずれだけを
/// その場で補正する。
/// 注意: チャンクをまたぐ構文（離れた位置の参照リンク定義など）は解決されない。
#[derive(Default)]
pub struct Analyzer {
    /// 解析のたびに増える番号
    seq: u64,
    /// 直前の解析での行の変化（None は全体の作り直し）
    last_change: Option<LineChange>,
    src: String,
    /// 前回のチャンク（範囲, 行数）
    chunks: Vec<(Range<usize>, usize)>,
    lines: Rc<Vec<LineInfo>>,
    next_group: usize,
}

fn shift_info(i: &mut LineInfo, delta: isize) {
    let shift = |r: &mut Range<usize>| {
        r.start = (r.start as isize + delta) as usize;
        r.end = (r.end as isize + delta) as usize;
    };
    shift(&mut i.range);
    i.spans.iter_mut().for_each(|(r, _)| shift(r));
    i.hidden.iter_mut().for_each(shift);
    i.replace.iter_mut().for_each(|(r, _)| shift(r));
    i.cells.iter_mut().for_each(shift);
    i.links.iter_mut().for_each(|(r, _)| shift(r));
    if let Some((r, _)) = i.image.as_mut() {
        shift(r);
    }
}

fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    // 8バイト単位で比較してから残りを比較
    let n = a.len().min(b.len());
    let mut i = 0;
    while i + 8 <= n && a[i..i + 8] == b[i..i + 8] {
        i += 8;
    }
    while i < n && a[i] == b[i] {
        i += 1;
    }
    i
}

fn common_suffix(a: &[u8], b: &[u8], max: usize) -> usize {
    let n = a.len().min(b.len()).min(max);
    let mut i = 0;
    while i + 8 <= n && a[a.len() - i - 8..a.len() - i] == b[b.len() - i - 8..b.len() - i] {
        i += 8;
    }
    while i < n && a[a.len() - 1 - i] == b[b.len() - 1 - i] {
        i += 1;
    }
    i
}

impl Analyzer {
    pub fn new() -> Self {
        Self::default()
    }

    /// 解析の通し番号。
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// 直前の解析での行の変化。None は全体を作り直したことを表す。
    pub fn last_change(&self) -> Option<LineChange> {
        self.last_change
    }

    /// 解析して結果を返す。呼び出し側が前回の `Rc` を手放していれば複製は起きない。
    pub fn analyze(&mut self, src: &str) -> Rc<Vec<LineInfo>> {
        self.seq += 1;
        if self.chunks.is_empty() {
            self.last_change = None;
            return self.full(src);
        }
        if self.src == src {
            self.last_change = Some(LineChange {
                start: 0,
                removed: 0,
                inserted: 0,
            });
            return self.lines.clone();
        }
        let old = self.src.as_bytes();
        let new = src.as_bytes();
        let prefix = common_prefix(old, new);
        let suffix = common_suffix(old, new, old.len().min(new.len()) - prefix);
        let delta = new.len() as isize - old.len() as isize;
        let old_change_end = old.len() - suffix;

        // 影響する最初のチャンク: 変更位置の直前の文字を含むチャンク
        // （チャンク先頭での変更は直前チャンクとの区切りを変えうる）
        let probe = prefix.saturating_sub(1);
        let a = self
            .chunks
            .partition_point(|(r, _)| r.end <= probe)
            .min(self.chunks.len() - 1);
        let start = self.chunks[a].0.start;

        // 旧チャンクの先頭位置（末尾側の一致部分にあるもの）で区切りが一致したら打ち切る
        let old_starts: Vec<usize> = self.chunks.iter().map(|(r, _)| r.start).collect();
        let (new_ranges, stop_at) = split_chunks_from(src, start, |p| {
            let op = p as isize - delta;
            op >= old_change_end as isize && old_starts.binary_search(&(op as usize)).is_ok()
        });
        let b = if stop_at == src.len() {
            self.chunks.len()
        } else {
            old_starts
                .binary_search(&((stop_at as isize - delta) as usize))
                .unwrap()
        };

        let line_count = |c: &[(Range<usize>, usize)]| c.iter().map(|x| x.1).sum::<usize>();
        let keep_head = line_count(&self.chunks[..a]);
        let old_mid_lines = line_count(&self.chunks[a..b]);
        let is_last_new = stop_at == src.len();

        let mut mid: Vec<LineInfo> = Vec::new();
        let mut mid_meta = Vec::with_capacity(new_ranges.len());
        let count = new_ranges.len();
        for (k, r) in new_ranges.into_iter().enumerate() {
            let last = is_last_new && k + 1 == count;
            let n = self.push_chunk(src, r.clone(), last, &mut mid);
            mid_meta.push((r, n));
        }

        let lines = Rc::make_mut(&mut self.lines);
        if delta != 0 {
            for info in &mut lines[keep_head + old_mid_lines..] {
                shift_info(info, delta);
            }
        }
        self.last_change = Some(LineChange {
            start: keep_head,
            removed: old_mid_lines,
            inserted: mid.len(),
        });
        lines.splice(keep_head..keep_head + old_mid_lines, mid);

        let tail: Vec<_> = self.chunks[b..]
            .iter()
            .map(|(r, n)| {
                (
                    (r.start as isize + delta) as usize..(r.end as isize + delta) as usize,
                    *n,
                )
            })
            .collect();
        self.chunks.truncate(a);
        self.chunks.extend(mid_meta);
        self.chunks.extend(tail);
        self.src.clear();
        self.src.push_str(src);
        self.lines.clone()
    }

    fn full(&mut self, src: &str) -> Rc<Vec<LineInfo>> {
        let ranges = split_chunks(src);
        let mut out = Vec::new();
        self.chunks.clear();
        let count = ranges.len();
        for (k, r) in ranges.into_iter().enumerate() {
            let n = self.push_chunk(src, r.clone(), k + 1 == count, &mut out);
            self.chunks.push((r, n));
        }
        self.lines = Rc::new(out);
        self.src = src.to_string();
        self.lines.clone()
    }

    /// チャンクを解析して `out` に追加し、追加した行数を返す。
    fn push_chunk(
        &mut self,
        src: &str,
        r: Range<usize>,
        last: bool,
        out: &mut Vec<LineInfo>,
    ) -> usize {
        let text = &src[r.clone()];
        let infos = analyze(text);
        // 改行で終わるチャンクの末尾の空行は次のチャンクの先頭行と重複する
        let n = if !last && text.ends_with('\n') {
            infos.len() - 1
        } else {
            infos.len()
        };
        let mut max_group = None::<usize>;
        for mut info in infos.into_iter().take(n) {
            shift_info(&mut info, r.start as isize);
            if let Some(g) = info.group {
                max_group = Some(max_group.map_or(g, |m: usize| m.max(g)));
                info.group = Some(g + self.next_group);
            }
            out.push(info);
        }
        if let Some(m) = max_group {
            self.next_group += m + 1;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<LineKind> {
        analyze(src).into_iter().map(|l| l.kind).collect()
    }

    fn shown(src: &str, line: usize) -> String {
        let infos = analyze(src);
        display_line(src, &infos[line], false).text
    }

    #[test]
    fn prefixes() {
        assert_eq!(list_prefix("- a").as_deref(), Some("- "));
        assert_eq!(list_prefix("  12. a").as_deref(), Some("  12. "));
        assert_eq!(list_prefix("- [ ] a").as_deref(), Some("- [ ] "));
        assert_eq!(list_prefix("-a"), None);
        assert_eq!(list_prefix("1a"), None);
        assert_eq!(quote_prefix("> > x").as_deref(), Some("> > "));
        assert_eq!(continuation_prefix("> - a").as_deref(), Some("> - "));
        assert_eq!(next_prefix("> 3. "), "> 4. ");
        assert_eq!(next_prefix("- [x] "), "- [ ] ");
    }

    #[test]
    fn line_kinds() {
        let src = "# H\n\npara\n- a\n1. b\n```rs\ncode\n```\n---\n> q\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
        let k = kinds(src);
        assert_eq!(k[0], LineKind::Heading(1));
        assert_eq!(k[1], LineKind::Blank);
        assert_eq!(k[2], LineKind::Paragraph);
        assert_eq!(
            k[3],
            LineKind::ListItem {
                ordered: false,
                task: None
            }
        );
        assert_eq!(
            k[4],
            LineKind::ListItem {
                ordered: true,
                task: None
            }
        );
        assert_eq!(
            &k[5..8],
            &[LineKind::CodeFence, LineKind::Code, LineKind::CodeFence]
        );
        assert_eq!(k[8], LineKind::Rule);
        assert_eq!(k[9], LineKind::Paragraph);
        assert_eq!(analyze(src)[9].quote_depth, 1);
        assert_eq!(
            &k[11..14],
            &[
                LineKind::Table { header: true },
                LineKind::TableDelimiter,
                LineKind::Table { header: false }
            ]
        );
    }

    #[test]
    fn setext_heading() {
        let k = kinds("Title\n=====\n");
        assert_eq!(k[0], LineKind::Heading(1));
        assert_eq!(k[1], LineKind::SetextUnderline);
    }

    #[test]
    fn hides_inline_markup() {
        assert_eq!(
            shown("a **bold** and *it* `c` ~~s~~", 0),
            "a bold and it c s"
        );
        assert_eq!(shown("[link](http://x) y", 0), "link y");
        assert_eq!(shown("## 見出し ##", 0), "見出し");
    }

    #[test]
    fn heading_prefix_hidden() {
        assert_eq!(shown("## 見出し", 0), "見出し");
        assert_eq!(shown("#", 0), "");
    }

    #[test]
    fn list_and_task_replacement() {
        assert_eq!(shown("- item", 0), "• item");
        assert_eq!(shown("- [ ] todo", 0), "• □ todo");
        assert_eq!(shown("- [x] done", 0), "• ■ done");
        assert_eq!(shown("1. one", 0), "1. one");
        let infos = analyze("- [x] done");
        assert_eq!(
            infos[0].kind,
            LineKind::ListItem {
                ordered: false,
                task: Some(true)
            }
        );
    }

    #[test]
    fn quote_and_fence_hidden() {
        assert_eq!(shown("> 引用", 0), "引用");
        let src = "```\nx\n```";
        assert_eq!(shown(src, 0), "");
        assert_eq!(shown(src, 1), "x");
    }

    #[test]
    fn active_line_shows_source_with_markup_runs() {
        let src = "a **b**";
        let infos = analyze(src);
        let d = display_line(src, &infos[0], true);
        assert_eq!(d.text, src);
        let markup: Vec<bool> = d.runs.iter().map(|(_, s)| s.markup).collect();
        assert_eq!(markup, vec![false, true, false, true]);
        assert!(d.runs[2].1.bold);
        assert_eq!(d.runs.iter().map(|r| r.0).sum::<usize>(), src.len());
    }

    #[test]
    fn runs_cover_text() {
        let src = "x **太字** `c` [l](u) - y";
        let infos = analyze(src);
        for active in [false, true] {
            let d = display_line(src, &infos[0], active);
            assert_eq!(d.runs.iter().map(|r| r.0).sum::<usize>(), d.text.len());
        }
    }

    #[test]
    fn position_mapping() {
        let src = "a **bc** d";
        let infos = analyze(src);
        let d = display_line(src, &infos[0], false);
        assert_eq!(d.text, "a bc d");
        assert_eq!(d.to_display(0), 0);
        assert_eq!(d.to_display(4), 2); // b
        assert_eq!(d.to_display(3), 2); // 隠れた '*' → 直後の表示位置
        assert_eq!(d.to_display(10), 6);
        assert_eq!(d.to_source(2), 2); // 'b' の手前 → 隠れた '**' の手前
        assert_eq!(d.to_source(3), 5);
        assert_eq!(d.to_source(6), 10);

        let src = "- x";
        let infos = analyze(src);
        let d = display_line(src, &infos[0], false);
        assert_eq!(d.text, "• x");
        assert_eq!(d.to_source(d.text.len()), 3);
        assert_eq!(d.to_display(2), "• ".len());
    }

    #[test]
    fn active_expands_groups() {
        let src = "p\n```\na\nb\n```\nq";
        let infos = analyze(src);
        let a_line = infos[3].range.start; // "b"
        assert_eq!(active_lines(&infos, a_line..a_line), 1..5);
        assert_eq!(active_lines(&infos, 0..0), 0..1);
        let end = src.len();
        assert_eq!(active_lines(&infos, end..end), 5..6);
    }

    #[test]
    fn crlf_lines() {
        let src = "# a\r\nb\r\n";
        let infos = analyze(src);
        assert_eq!(infos[0].range, 0..3);
        assert_eq!(infos[1].range, 5..6);
        assert_eq!(display_line(src, &infos[0], false).text, "a");
    }

    fn normalize(v: Vec<LineInfo>) -> Vec<LineInfo> {
        v.into_iter()
            .map(|mut l| {
                l.group = l.group.map(|_| 0);
                if l.kind == LineKind::Blank {
                    l.list_depth = 0;
                    l.quote_depth = 0;
                }
                l
            })
            .collect()
    }

    #[test]
    fn chunks_cover_source_and_respect_fences() {
        let src = "a\n\nb\n```\nx\n\ny\n```\n\n- l\n\n  - n\n\nc";
        let chunks = split_chunks(src);
        let joined: String = chunks.iter().map(|r| &src[r.clone()]).collect();
        assert_eq!(joined, src);
        let texts: Vec<&str> = chunks.iter().map(|r| &src[r.clone()]).collect();
        assert_eq!(
            texts,
            vec!["a\n\n", "b\n```\nx\n\ny\n```\n\n", "- l\n\n  - n\n\n", "c"]
        );
    }

    #[test]
    fn chunked_analysis_matches_full() {
        let src = include_str!("../../../examples/sample.ja.md");
        let mut a = Analyzer::new();
        let check = |a: &mut Analyzer, s: &str| {
            assert_eq!(normalize((*a.analyze(s)).clone()), normalize(analyze(s)));
        };
        check(&mut a, src);
        // 2回目（差分なし）も同じ
        check(&mut a, src);
        // 中ほどの編集・挿入・削除・末尾の編集・先頭の編集
        let edited = src.replace("箇条書き", "**箇条**書き");
        check(&mut a, &edited);
        let edited2 = edited.replace("## 引用とコード", "## 引用とコード\n\n追加の段落\n\n- x");
        check(&mut a, &edited2);
        check(&mut a, &edited);
        check(&mut a, &(edited.clone() + "\n末尾"));
        check(&mut a, &("先頭\n\n".to_string() + &edited));
        check(&mut a, "");
        check(&mut a, src);
    }

    #[test]
    fn incremental_matches_full_on_many_edits() {
        // 擬似乱数で編集を繰り返し、毎回全文解析と一致することを確かめる
        let base = include_str!("../../../examples/sample.ja.md");
        let pieces = [
            "a", "\n", "\n\n", "```", "- ", "  ", "# ", "**", "> ", "|", "あ",
        ];
        let mut text = base.to_string();
        let mut a = Analyzer::new();
        let mut seed: u64 = 12345;
        let mut rand = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as usize) % n.max(1)
        };
        for _ in 0..400 {
            let mut pos = rand(text.len() + 1);
            while !text.is_char_boundary(pos) {
                pos -= 1;
            }
            if rand(3) == 0 && pos < text.len() {
                let mut end = (pos + rand(8) + 1).min(text.len());
                while !text.is_char_boundary(end) {
                    end += 1;
                }
                text.replace_range(pos..end, "");
            } else {
                text.insert_str(pos, pieces[rand(pieces.len())]);
            }
            let lines = a.analyze(&text);
            // 毎フレーム通る表示変換も両モードで検査する
            for info in lines.iter() {
                for active in [false, true] {
                    let d = display_line(&text, info, active);
                    assert_eq!(d.runs.iter().map(|r| r.0).sum::<usize>(), d.text.len());
                    let line_len = info.range.len();
                    for off in 0..=line_len {
                        if text.is_char_boundary(info.range.start + off) {
                            let disp = d.to_display(off);
                            assert!(disp <= d.text.len());
                            assert!(d.to_source(disp) <= line_len);
                        }
                    }
                }
            }
            let inc = normalize((*lines).clone());
            let full = normalize(Analyzer::new().analyze(&text).as_ref().clone());
            assert_eq!(inc, full, "mismatch after edit; text = {text:?}");
        }
    }

    #[test]
    fn table_cell_ranges() {
        let cells = |l: &str| -> Vec<String> {
            table_cells(l)
                .into_iter()
                .map(|r| l[r].to_string())
                .collect()
        };
        assert_eq!(cells("| a | bb |"), vec!["a", "bb"]);
        assert_eq!(cells("a|b"), vec!["a", "b"]);
        assert_eq!(cells("| a |  |"), vec!["a", ""]);
        assert_eq!(cells(r"| a \| b | `x|y` |"), vec![r"a \| b", "`x|y`"]);
        assert_eq!(cells("  | 日本語 | ✅ |  "), vec!["日本語", "✅"]);
    }

    #[test]
    fn table_display_hides_pipes() {
        let src = "| a | **b** |\n|---|---|\n| 1 | 2 |";
        let infos = analyze(src);
        assert_eq!(infos[0].cells.len(), 2);
        assert_eq!(&src[infos[0].cells[1].clone()], "**b**");
        assert_eq!(display_line(src, &infos[0], false).text, "ab");
        assert_eq!(display_line(src, &infos[1], false).text, "");
        assert_eq!(display_line(src, &infos[2], false).text, "12");
        // 編集中は生テキスト
        assert_eq!(display_line(src, &infos[0], true).text, "| a | **b** |");
    }

    #[test]
    fn links_and_images() {
        let src = "see [a](http://x.test) and [b](./b.md)\n\n![alt](img/p.png)\n\ntext ![i](q.png)";
        let infos = analyze(src);
        let urls: Vec<&str> = infos[0].links.iter().map(|(_, u)| u.as_str()).collect();
        assert_eq!(urls, vec!["http://x.test", "./b.md"]);
        assert_eq!(&src[infos[0].links[0].0.clone()], "[a](http://x.test)");
        assert_eq!(
            infos[2].image.as_ref().map(|(_, u)| u.as_str()),
            Some("img/p.png")
        );
        // 文中の画像は行画像として扱わない
        assert_eq!(infos[4].image, None);
        // 差分解析でも位置がずれない
        let mut a = Analyzer::new();
        a.analyze(src);
        let edited = format!("前置き\n\n{src}");
        let inc = a.analyze(&edited);
        let (r, _) = inc[4].image.clone().unwrap();
        assert_eq!(&edited[r], "![alt](img/p.png)");
    }

    #[test]
    fn reports_line_change() {
        let mut a = Analyzer::new();
        a.analyze("a\n\nb\n\nc");
        assert_eq!(a.last_change(), None);
        a.analyze("a\n\nbx\ny\n\nc");
        let ch = a.last_change().unwrap();
        // "b" のチャンク（b と空行）が "bx, y, 空行" に置き換わる
        assert_eq!(
            ch,
            LineChange {
                start: 2,
                removed: 2,
                inserted: 3
            }
        );
        a.analyze("a\n\nbx\ny\n\nc");
        assert_eq!(a.last_change().unwrap().inserted, 0);
    }

    #[test]
    fn chunked_groups_are_unique() {
        let src = "```\na\n```\n\n```\nb\n```\n";
        let infos = Analyzer::new().analyze(src);
        let infos = &*infos;
        assert_ne!(infos[0].group, infos[4].group);
        assert_eq!(infos[0].group, infos[2].group);
    }

    #[test]
    fn chunked_empty_and_trailing_newline() {
        let mut a = Analyzer::new();
        assert_eq!(a.analyze("").len(), 1);
        assert_eq!(a.analyze("a\n\nb\n").len(), analyze("a\n\nb\n").len());
    }
}
