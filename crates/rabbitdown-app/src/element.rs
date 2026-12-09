//! エディタの描画要素。
//!
//! 見えている行だけを整形・描画する。行の高さはキャッシュし、
//! 未計測の行は推定値で扱う（スクロール位置の計算用）。

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ElementId, ElementInputHandler, Entity, FontStyle,
    FontWeight, GlobalElementId, Hsla, LayoutId, Pixels, Point, StrikethroughStyle, Style,
    TextAlign, TextRun, UnderlineStyle, Window, WrappedLine, fill, font, img, point, prelude::*,
    px, relative, size,
};
use rabbitdown_core::markdown::{self, DisplayLine, InlineStyle, LineChange, LineInfo, LineKind};

use crate::layout;
use crate::links;
use crate::theme::Theme;
use crate::view::EditorView;

/// 本文左右の余白
const SIDE_PADDING: f32 = 40.;
const TOP_PADDING: f32 = 28.;
/// リスト・引用1段あたりの字下げ
const INDENT_STEP: f32 = 22.;

/// 全行の高さの索引。
///
/// 文書（version）や幅が変わったときだけ全行のキーと高さを作り直し、
/// フレームごとの処理は見えている行とアクティブ行に限定する。
#[derive(Default)]
pub struct HeightIndex {
    version: Option<u64>,
    /// 最後に反映した解析の通し番号
    seq: u64,
    width: Pixels,
    /// 非アクティブ表示時の行キー（内容のハッシュ）
    keys: Vec<u64>,
    /// 非アクティブ表示時の行の高さ（計測済み or 推定）
    pub heights: Vec<f32>,
    /// 計測済みの高さ（キー → 高さ）。アクティブ表示はキーの最上位ビットを反転
    measured: HashMap<u64, f32>,
}

const ACTIVE_BIT: u64 = 1 << 63;

impl HeightIndex {
    /// 解析結果に合わせる。`seq`/`change` は解析器の通し番号と直前の行の変化で、
    /// 直前の解析だけを取りこぼしなく反映する場合は変化した行だけ更新する。
    #[allow(clippy::too_many_arguments)]
    pub fn sync(
        &mut self,
        version: u64,
        seq: u64,
        change: Option<LineChange>,
        width: Pixels,
        src: &str,
        infos: &[LineInfo],
        estimate: impl Fn(&LineInfo) -> Pixels,
    ) {
        if self.width != width {
            self.measured.clear();
            self.width = width;
            self.version = None;
        }
        if self.version == Some(version) && self.seq == seq && self.keys.len() == infos.len() {
            return;
        }
        let key_of = |info: &LineInfo| {
            let mut h = DefaultHasher::new();
            src[info.range.clone()].hash(&mut h);
            info.kind.hash(&mut h);
            info.quote_depth.hash(&mut h);
            info.list_depth.hash(&mut h);
            h.finish() & !ACTIVE_BIT
        };
        let incremental = match change {
            Some(ch) if self.version.is_some() && seq == self.seq + 1 => {
                let new_len = self.keys.len() - ch.removed + ch.inserted;
                (new_len == infos.len() && ch.start + ch.removed <= self.keys.len()).then_some(ch)
            }
            _ => None,
        };
        if let Some(ch) = incremental {
            let range = ch.start..ch.start + ch.removed;
            let new_keys: Vec<u64> = infos[ch.start..ch.start + ch.inserted]
                .iter()
                .map(key_of)
                .collect();
            let new_heights: Vec<f32> = new_keys
                .iter()
                .zip(&infos[ch.start..ch.start + ch.inserted])
                .map(|(k, info)| {
                    self.measured
                        .get(k)
                        .copied()
                        .unwrap_or_else(|| f32::from(estimate(info)))
                })
                .collect();
            self.keys.splice(range.clone(), new_keys);
            self.heights.splice(range, new_heights);
        } else {
            self.keys.clear();
            self.heights.clear();
            for info in infos {
                let key = key_of(info);
                let height = self
                    .measured
                    .get(&key)
                    .copied()
                    .unwrap_or_else(|| f32::from(estimate(info)));
                self.keys.push(key);
                self.heights.push(height);
            }
        }
        self.seq = seq;
        // 古い計測値が無制限に増えないよう、ある程度で捨てる
        if self.measured.len() > self.keys.len() * 4 + 4096 {
            self.measured.clear();
        }
        self.version = Some(version);
    }

    pub fn active_height(&self, i: usize, estimate: impl FnOnce() -> Pixels) -> f32 {
        self.measured
            .get(&(self.keys[i] | ACTIVE_BIT))
            .copied()
            .unwrap_or_else(|| f32::from(estimate()))
    }

    pub fn apply_overrides(&mut self, overrides: &[(usize, f32)]) -> Vec<(usize, f32)> {
        overrides
            .iter()
            .map(|&(i, h)| {
                let old = self.heights[i];
                self.heights[i] = h;
                (i, old)
            })
            .collect()
    }

    pub fn restore(&mut self, saved: Vec<(usize, f32)>) {
        for (i, h) in saved {
            self.heights[i] = h;
        }
    }

    /// 実測した高さを記録する。
    pub fn record(&mut self, i: usize, active: bool, height: f32) {
        let key = if active {
            self.keys[i] | ACTIVE_BIT
        } else {
            self.keys[i]
        };
        self.measured.insert(key, height);
        self.heights[i] = height;
    }
}

/// 描画済みの1行。
pub struct VisibleLine {
    /// ソース上の行範囲（改行を含まない）
    pub range: std::ops::Range<usize>,
    pub display: DisplayLine,
    pub wrapped: WrappedLine,
    /// テキスト描画の原点（ウィンドウ座標）
    pub origin: Point<Pixels>,
    pub line_height: Pixels,
    /// この行全体の高さ（上下余白込み）
    pub height: Pixels,
    /// 行の上端（ウィンドウ座標）
    pub top: Pixels,
    /// 表の行（非編集時）のセル。空でなければ `wrapped` の代わりにこちらを描画する
    pub cells: Vec<CellLayout>,
}

/// 表のセル1つ分のレイアウト。
pub struct CellLayout {
    /// 行の表示テキスト内の範囲
    pub disp: std::ops::Range<usize>,
    pub origin: Point<Pixels>,
    pub wrapped: WrappedLine,
    /// セル左端（余白込み）
    pub left: Pixels,
}

/// 表のセルの左右余白
const CELL_PAD: f32 = 12.;

/// 1フレーム分のレイアウト結果。
pub struct Frame {
    pub viewport_height: Pixels,
    pub lines: Vec<VisibleLine>,
    /// 描画する矩形（背景・選択・装飾）
    pub quads: Vec<(Bounds<Pixels>, Hsla)>,
    pub cursor: Option<Bounds<Pixels>>,
    pub scrollbar: Option<Bounds<Pixels>>,
}

impl Frame {
    /// ソースオフセットのキャレット位置（行上端の座標）と行の高さ。
    pub fn caret_position(&self, offset: usize) -> Option<(Point<Pixels>, Pixels)> {
        let line = self
            .lines
            .iter()
            .find(|l| l.range.start <= offset && offset <= l.range.end)?;
        let disp = line.display.to_display(offset - line.range.start);
        let p = line
            .wrapped
            .position_for_index(disp, line.line_height)
            .unwrap_or_else(|| point(line.wrapped.width(), px(0.)));
        Some((line.origin + p, line.line_height))
    }

    /// 座標 → ソースオフセット。`strict` なら表示行の外では None。
    pub fn offset_for_point(&self, p: Point<Pixels>, strict: bool) -> Option<usize> {
        if self.lines.is_empty() {
            return None;
        }
        let line = match self
            .lines
            .iter()
            .find(|l| p.y >= l.top && p.y < l.top + l.height)
        {
            Some(l) => l,
            None if strict => return None,
            None => {
                if p.y < self.lines[0].top {
                    &self.lines[0]
                } else {
                    self.lines.last().unwrap()
                }
            }
        };
        if !line.cells.is_empty() {
            // 表のセル: x 座標でセルを選び、その中の位置を求める
            let cell = line
                .cells
                .iter()
                .rev()
                .find(|c| p.x >= c.left)
                .unwrap_or(&line.cells[0]);
            let local = p - cell.origin;
            let local = point(local.x.max(px(0.)), px(0.));
            let idx = match cell
                .wrapped
                .closest_index_for_position(local, line.line_height)
            {
                Ok(i) | Err(i) => i,
            };
            let disp = (cell.disp.start + idx).min(cell.disp.end);
            return Some(line.range.start + line.display.to_source(disp));
        }
        let local = p - line.origin;
        // 行の上下余白をクリックした場合も行内に収める
        let max_y = line.wrapped.size(line.line_height).height - px(1.);
        let local = point(
            local.x.max(px(0.)),
            local.y.clamp(px(0.), max_y.max(px(0.))),
        );
        let disp = match line
            .wrapped
            .closest_index_for_position(local, line.line_height)
        {
            Ok(i) | Err(i) => i,
        };
        let disp = disp.min(line.display.text.len());
        Some(line.range.start + line.display.to_source(disp))
    }
}

pub struct EditorElement {
    view: Entity<EditorView>,
}

impl EditorElement {
    pub fn new(view: Entity<EditorView>) -> Self {
        Self { view }
    }
}

impl IntoElement for EditorElement {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Option<(Rc<Frame>, Vec<AnyElement>)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (frame, images) = self
            .view
            .update(cx, |view, cx| layout_frame(view, bounds, window, cx));
        Some((Rc::new(frame), images))
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((frame, mut images)) = prepaint.take() else {
            return;
        };
        let (focus_handle, cursor_color) = {
            let v = self.view.read(cx);
            (v.focus_handle.clone(), v.theme.cursor)
        };
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for (b, color) in &frame.quads {
                window.paint_quad(fill(*b, *color));
            }
            for line in &frame.lines {
                line.wrapped
                    .paint_background(
                        line.origin,
                        line.line_height,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    )
                    .ok();
            }
            for line in &frame.lines {
                for cell in &line.cells {
                    cell.wrapped
                        .paint(
                            cell.origin,
                            line.line_height,
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        )
                        .ok();
                }
            }
            for line in &frame.lines {
                line.wrapped
                    .paint(
                        line.origin,
                        line.line_height,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    )
                    .ok();
            }
            for image in &mut images {
                image.paint(window, cx);
            }
            if focus_handle.is_focused(window)
                && let Some(c) = frame.cursor
            {
                window.paint_quad(fill(c, cursor_color));
            }
            if let Some(sb) = frame.scrollbar {
                let color = self.view.read(cx).theme.scrollbar;
                window.paint_quad(fill(sb, color).corner_radii(px(3.)));
            }
        });
        self.view.update(cx, |view, _| view.frame = Some(frame));
    }
}

/// 行の表示パラメータ（フォントサイズ・字下げ・上下余白）。
struct LineMetrics {
    font_size: Pixels,
    line_height: Pixels,
    indent: Pixels,
    pad_top: Pixels,
    pad_bottom: Pixels,
}

fn metrics(theme: &Theme, info: &LineInfo, active: bool) -> LineMetrics {
    let base = theme.font_size;
    let (font_size, pad_top, pad_bottom) = match info.kind {
        LineKind::Heading(level) => {
            let s = base * Theme::heading_scale(level);
            (s, base * 0.6, base * 0.25)
        }
        LineKind::Table { .. } if !active => (base, px(5.), px(5.)),
        LineKind::Code
        | LineKind::CodeFence
        | LineKind::Table { .. }
        | LineKind::TableDelimiter => (base * 0.92, px(0.), px(0.)),
        _ => (base, px(0.), px(0.)),
    };
    let line_height = match info.kind {
        LineKind::Table { .. } if !active => font_size * 1.5,
        LineKind::Code
        | LineKind::CodeFence
        | LineKind::Table { .. }
        | LineKind::TableDelimiter => font_size * 1.55,
        LineKind::Heading(_) => font_size * 1.35,
        _ => font_size * theme.line_height_ratio,
    };
    let mut indent = px(INDENT_STEP) * info.quote_depth as f32;
    if matches!(info.kind, LineKind::Code | LineKind::CodeFence) {
        indent += px(12.);
    }
    LineMetrics {
        font_size,
        line_height,
        indent,
        pad_top,
        pad_bottom,
    }
}

/// 非編集時に高さを詰める行（空行・コードフェンス）。
fn collapsed_height(info: &LineInfo, active: bool, m: &LineMetrics) -> Option<Pixels> {
    if active {
        return None;
    }
    match info.kind {
        LineKind::Blank => Some(m.line_height * 0.55),
        LineKind::CodeFence => Some(px(10.)),
        LineKind::SetextUnderline => Some(px(4.)),
        LineKind::Rule => Some(m.line_height),
        LineKind::TableDelimiter => Some(px(0.)),
        _ => None,
    }
}

fn runs_for(
    theme: &Theme,
    display: &DisplayLine,
    marked: Option<std::ops::Range<usize>>,
) -> Vec<TextRun> {
    // 表は編集中（生テキスト）のみ等幅
    let is_code_line = match display.kind {
        LineKind::Code | LineKind::CodeFence => true,
        LineKind::Table { .. } | LineKind::TableDelimiter => display.active,
        _ => false,
    };
    let heading = matches!(display.kind, LineKind::Heading(_))
        || (matches!(display.kind, LineKind::Table { header: true }) && !display.active);
    let task_done = matches!(
        display.kind,
        LineKind::ListItem {
            task: Some(true),
            ..
        }
    ) && !display.active;

    let make = |len: usize, st: InlineStyle| {
        let family = if is_code_line || st.code {
            theme.mono_font
        } else if st.italic {
            theme.italic_font
        } else {
            theme.body_font
        };
        let mut f = font(family);
        if st.bold || heading {
            f.weight = FontWeight::BOLD;
        }
        if st.italic {
            f.style = FontStyle::Italic;
        }
        let color = if st.markup {
            theme.muted
        } else if st.link {
            theme.accent
        } else if task_done {
            theme.muted
        } else {
            theme.text
        };
        TextRun {
            len,
            font: f,
            color,
            background_color: (st.code && !is_code_line && !st.markup)
                .then_some(theme.inline_code_bg),
            underline: st.link.then_some(UnderlineStyle {
                thickness: px(1.),
                color: Some(theme.accent),
                wavy: false,
            }),
            strikethrough: (st.strike || task_done).then_some(StrikethroughStyle {
                thickness: px(1.),
                color: Some(color),
            }),
        }
    };

    // 斜体用フォントは和文を持たないため、斜体の run は欧文部分だけ斜体にし、
    // それ以外の文字は本文フォント（立体）で描く
    let mut runs: Vec<TextRun> = Vec::with_capacity(display.runs.len());
    let mut pos = 0;
    for (len, st) in &display.runs {
        let (len, st) = (*len, *st);
        if st.italic && !st.code && !is_code_line {
            for (seg_len, latin) in latin_segments(&display.text[pos..pos + len]) {
                let seg_style = InlineStyle {
                    italic: latin,
                    ..st
                };
                runs.push(make(seg_len, seg_style));
            }
        } else {
            runs.push(make(len, st));
        }
        pos += len;
    }
    if runs.is_empty() {
        runs.push(make(0, InlineStyle::default()));
    }

    // IME の未確定文字列に下線を引く（表示オフセットで分割）
    if let Some(m) = marked {
        let mut out = Vec::with_capacity(runs.len() + 2);
        let mut pos = 0;
        for run in runs {
            let (s, e) = (pos, pos + run.len);
            pos = e;
            let cuts = [s, m.start.clamp(s, e), m.end.clamp(s, e), e];
            for w in cuts.windows(2) {
                if w[1] > w[0] {
                    let mut r = run.clone();
                    r.len = w[1] - w[0];
                    if w[0] >= m.start && w[1] <= m.end {
                        r.underline = Some(UnderlineStyle {
                            thickness: px(1.5),
                            color: Some(theme.marked_underline),
                            wavy: false,
                        });
                    }
                    out.push(r);
                }
            }
        }
        runs = out;
    }
    runs
}

/// 行の高さを推定（未計測なら1行分）。
fn estimate_height(theme: &Theme, info: &LineInfo, active: bool) -> Pixels {
    let m = metrics(theme, info, active);
    collapsed_height(info, active, &m).unwrap_or(m.line_height + m.pad_top + m.pad_bottom)
}

pub fn layout_frame(
    view: &mut EditorView,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> (Frame, Vec<AnyElement>) {
    let mut images: Vec<AnyElement> = Vec::new();
    let t0 = std::time::Instant::now();
    let theme = view.theme.clone();
    let (src, infos) = view.snapshot();
    let t_analyze = t0.elapsed();
    let sel = view.state.selection();
    let marked = view.state.marked_range();
    let cursor = sel.head;

    let content_width = (bounds.size.width - px(SIDE_PADDING * 2.)).min(theme.max_content_width);
    let content_left = bounds.origin.x + (bounds.size.width - content_width) / 2.;
    let viewport = bounds.size.height;

    let active = markdown::active_lines(&infos, sel.range());
    let is_active = |i: usize| active.contains(&i);

    let version = view.state.version();
    let t_sync = std::time::Instant::now();
    let seq = view.analyzer().seq();
    let change = view.analyzer().last_change();
    view.heights
        .sync(version, seq, change, content_width, &src, &infos, |info| {
            estimate_height(&theme, info, false)
        });
    // アクティブ行だけ高さを差し替える（終わったら戻す）
    let overrides: Vec<(usize, f32)> = active
        .clone()
        .filter(|&i| i < infos.len())
        .map(|i| {
            (
                i,
                view.heights
                    .active_height(i, || estimate_height(&theme, &infos[i], true)),
            )
        })
        .collect();
    let t_sync = t_sync.elapsed();
    let saved = view.heights.apply_overrides(&overrides);
    let heights = &view.heights.heights;
    let total: f32 = heights.iter().sum::<f32>() + TOP_PADDING * 2.;

    // カーソル行が見えるようにスクロール
    let mut scroll_top = f32::from(view.scroll_top);
    if view.autoscroll {
        let line = infos
            .partition_point(|l| l.range.start <= cursor)
            .saturating_sub(1);
        let top = layout::line_top(heights, line) + TOP_PADDING;
        let h = heights.get(line).copied().unwrap_or(0.);
        scroll_top = layout::reveal(
            scroll_top,
            f32::from(viewport),
            top,
            h,
            f32::from(view.line_height()),
        );
        view.autoscroll = false;
    }
    scroll_top = layout::clamp_scroll(scroll_top, total, f32::from(viewport));
    view.scroll_top = px(scroll_top);

    let (first, first_y, end) = layout::visible_range(
        heights,
        (scroll_top - TOP_PADDING).max(0.),
        f32::from(viewport) + TOP_PADDING,
    );

    let mut lines = Vec::new();
    let mut quads: Vec<(Bounds<Pixels>, Hsla)> = Vec::new();
    let mut cursor_quad = None;
    let mut y = bounds.origin.y + px(TOP_PADDING + first_y - scroll_top);
    let sel_range = sel.range();

    let t_lines = std::time::Instant::now();
    for i in first..end {
        let info = &infos[i];
        let a = is_active(i);
        let m = metrics(&theme, info, a);
        let display = markdown::display_line(&src, info, a);
        let text_width = (content_width - m.indent).max(px(50.));

        // 未確定文字列の表示オフセット
        let marked_disp = marked.as_ref().and_then(|mr| {
            (mr.start >= info.range.start && mr.end <= info.range.end).then(|| {
                display.to_display(mr.start - info.range.start)
                    ..display.to_display(mr.end - info.range.start)
            })
        });
        let runs = runs_for(&theme, &display, marked_disp);
        let wrapped = window
            .text_system()
            .shape_text(
                display.text.clone().into(),
                m.font_size,
                &runs,
                Some(text_width),
                None,
            )
            .ok()
            .and_then(|mut v| {
                if v.is_empty() {
                    None
                } else {
                    Some(v.remove(0))
                }
            })
            .unwrap_or_default();

        // ---- 表（非編集時）: セルごとに配置 ----
        let mut cells = Vec::new();
        let is_table_row =
            !a && matches!(info.kind, LineKind::Table { .. }) && !info.cells.is_empty();
        let wrapped = if is_table_row {
            let widths = table_column_widths(view, &infos, i, &src, &theme, window);
            let mut x = content_left + m.indent;
            let origin_y = y + m.pad_top;
            for (j, c) in info.cells.iter().enumerate() {
                let disp = display.to_display(c.start - info.range.start)
                    ..display.to_display(c.end - info.range.start);
                let cell_runs = slice_runs(&runs, disp.clone());
                let cell_text = display.text[disp.clone()].to_string();
                let w = window
                    .text_system()
                    .shape_text(cell_text.into(), m.font_size, &cell_runs, None, None)
                    .ok()
                    .and_then(|mut v| {
                        if v.is_empty() {
                            None
                        } else {
                            Some(v.remove(0))
                        }
                    })
                    .unwrap_or_default();
                let col_w = widths.get(j).copied().unwrap_or(px(60.));
                cells.push(CellLayout {
                    disp,
                    origin: point(x + px(CELL_PAD), origin_y),
                    wrapped: w,
                    left: x,
                });
                x += col_w;
            }
            WrappedLine::default()
        } else {
            wrapped
        };

        // ---- 画像だけの行（非編集時）: 画像を表示 ----
        let mut image_h = None;
        let wrapped = match (&info.image, a) {
            (Some((_, dest)), false) => {
                match image_source(view.path.as_deref(), dest) {
                    Some(path) => {
                        let mut el = img(path)
                            .max_w(content_width - m.indent)
                            .max_h(px(MAX_IMAGE_HEIGHT))
                            .into_any_element();
                        let size = el.layout_as_root(
                            size(
                                AvailableSpace::Definite(content_width - m.indent),
                                AvailableSpace::MinContent,
                            ),
                            window,
                            cx,
                        );
                        if size.height > px(1.) {
                            el.prepaint_at(point(content_left + m.indent, y + px(4.)), window, cx);
                            images.push(el);
                            image_h = Some(size.height + px(8.));
                            WrappedLine::default()
                        } else {
                            // 読み込み中・失敗時は代替としてテキストを表示
                            wrapped
                        }
                    }
                    None => wrapped,
                }
            }
            _ => wrapped,
        };

        let text_h = wrapped.size(m.line_height).height.max(m.line_height);
        let height = image_h
            .or_else(|| collapsed_height(info, a, &m))
            .unwrap_or(text_h + m.pad_top + m.pad_bottom);
        view.heights.record(i, a, f32::from(height));

        let top = y;
        let origin = point(content_left + m.indent, top + m.pad_top);

        // ---- 装飾 ----
        match info.kind {
            LineKind::Code | LineKind::CodeFence => {
                quads.push((
                    Bounds::new(point(content_left, top), size(content_width, height)),
                    theme.code_bg,
                ));
            }
            LineKind::Rule if !a => {
                quads.push((
                    Bounds::new(
                        point(content_left, top + height / 2.),
                        size(content_width, px(2.)),
                    ),
                    theme.rule,
                ));
            }
            LineKind::Heading(level) if level <= 2 && !a => {
                quads.push((
                    Bounds::new(
                        point(content_left, top + height - px(4.)),
                        size(content_width, px(1.)),
                    ),
                    theme.rule,
                ));
            }
            _ => {}
        }
        if is_table_row {
            let widths = table_column_widths(view, &infos, i, &src, &theme, window);
            let left = content_left + m.indent;
            let total_w: Pixels = widths.iter().copied().fold(px(0.), |a, b| a + b);
            if matches!(info.kind, LineKind::Table { header: true }) {
                quads.push((
                    Bounds::new(point(left, top), size(total_w, height)),
                    theme.code_bg,
                ));
                quads.push((
                    Bounds::new(point(left, top), size(total_w, px(1.))),
                    theme.rule,
                ));
            }
            quads.push((
                Bounds::new(point(left, top + height - px(1.)), size(total_w, px(1.))),
                theme.rule,
            ));
            let mut x = left;
            quads.push((Bounds::new(point(x, top), size(px(1.), height)), theme.rule));
            for w in &widths {
                x += *w;
                quads.push((
                    Bounds::new(point(x - px(1.), top), size(px(1.), height)),
                    theme.rule,
                ));
            }
            // 行全体が選択範囲に含まれるときは行をハイライト
            if !sel.is_empty()
                && sel_range.start <= info.range.start
                && sel_range.end >= info.range.end
            {
                quads.push((
                    Bounds::new(point(left, top), size(total_w, height)),
                    theme.selection,
                ));
            }
        }
        for d in 0..info.quote_depth {
            quads.push((
                Bounds::new(
                    point(content_left + px(INDENT_STEP) * d as f32 + px(4.), top),
                    size(px(3.), height),
                ),
                theme.quote_bar,
            ));
        }

        // ---- 選択範囲 ----
        let lr = info.range.clone();
        if !sel.is_empty() && sel_range.start <= lr.end && sel_range.end >= lr.start {
            let s = sel_range.start.max(lr.start) - lr.start;
            let e = sel_range.end.min(lr.end) - lr.start;
            let pos = |src_off: usize| {
                let d = display.to_display(src_off);
                wrapped
                    .position_for_index(d, m.line_height)
                    .unwrap_or_else(|| point(wrapped.width(), px(0.)))
            };
            let (ps, pe) = (pos(s), pos(e));
            let extend = sel_range.end > lr.end;
            for (x, ry, w, h) in layout::selection_rects(
                (f32::from(ps.x), f32::from(ps.y)),
                (f32::from(pe.x), f32::from(pe.y)),
                f32::from(m.line_height),
                f32::from(text_width),
                extend,
            ) {
                quads.push((
                    Bounds::new(origin + point(px(x), px(ry)), size(px(w), px(h))),
                    theme.selection,
                ));
            }
        }

        // ---- カーソル ----
        if sel.head >= lr.start && sel.head <= lr.end && a {
            let d = display.to_display(sel.head - lr.start);
            let p = wrapped
                .position_for_index(d, m.line_height)
                .unwrap_or_else(|| point(wrapped.width(), px(0.)));
            cursor_quad = Some(Bounds::new(origin + p, size(px(2.), m.line_height)));
        }

        lines.push(VisibleLine {
            range: lr,
            display,
            wrapped,
            origin,
            line_height: m.line_height,
            height,
            top,
            cells,
        });
        y += height;
    }

    let t_lines = t_lines.elapsed();
    view.heights.restore(saved);

    let scrollbar =
        layout::scrollbar_thumb(scroll_top, total, f32::from(viewport)).map(|(t, h)| {
            Bounds::new(
                point(bounds.right() - px(8.), bounds.origin.y + px(t)),
                size(px(5.), px(h)),
            )
        });

    log::debug!(
        "layout: {} lines total, {} visible, analyze {:?}, heights {:?}, lines {:?}, total {:?}",
        infos.len(),
        lines.len(),
        t_analyze,
        t_sync,
        t_lines,
        t0.elapsed()
    );

    (
        Frame {
            viewport_height: viewport,
            lines,
            quads,
            cursor: cursor_quad,
            scrollbar,
        },
        images,
    )
}

/// 画像の最大表示高さ
const MAX_IMAGE_HEIGHT: f32 = 640.;

/// 画像の読み込み元（ローカルファイルのみ。URL は未対応で None）。
fn image_source(base: Option<&std::path::Path>, dest: &str) -> Option<std::path::PathBuf> {
    match links::resolve(base, dest)? {
        links::Target::File(p) | links::Target::Markdown(p) => p.exists().then_some(p),
        links::Target::Url(u) => u
            .strip_prefix("file://")
            .map(std::path::PathBuf::from)
            .filter(|p| p.exists()),
    }
}

/// 斜体を付けられる欧文の文字か（ラテン・ギリシャ・キリル文字と記号類）。
fn is_latin(c: char) -> bool {
    (c as u32) < 0x0530 || (0x1E00..=0x206F).contains(&(c as u32))
}

/// 文字列を「欧文の連続」と「それ以外の連続」に分ける。戻り値は (バイト長, 欧文か)。
fn latin_segments(s: &str) -> Vec<(usize, bool)> {
    let mut out: Vec<(usize, bool)> = Vec::new();
    for c in s.chars() {
        let latin = is_latin(c);
        match out.last_mut() {
            Some((len, l)) if *l == latin => *len += c.len_utf8(),
            _ => out.push((c.len_utf8(), latin)),
        }
    }
    if out.is_empty() {
        out.push((0, true));
    }
    out
}

/// 表示 run 列から表示範囲 `r` の部分を切り出す。
fn slice_runs(runs: &[TextRun], r: std::ops::Range<usize>) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut pos = 0;
    for run in runs {
        let (s, e) = (pos, pos + run.len);
        pos = e;
        let (a, b) = (s.max(r.start), e.min(r.end));
        if a < b {
            let mut x = run.clone();
            x.len = b - a;
            out.push(x);
        }
    }
    if out.is_empty()
        && let Some(first) = runs.first()
    {
        let mut x = first.clone();
        x.len = 0;
        out.push(x);
    }
    out
}

/// 表（line `i` を含むグループ）の列幅。内容のハッシュでキャッシュする。
fn table_column_widths(
    view: &mut EditorView,
    infos: &[LineInfo],
    i: usize,
    src: &str,
    theme: &Theme,
    window: &mut Window,
) -> Vec<Pixels> {
    let Some(g) = infos[i].group else {
        return Vec::new();
    };
    let mut first = i;
    while first > 0 && infos[first - 1].group == Some(g) {
        first -= 1;
    }
    let mut last = i;
    while last + 1 < infos.len() && infos[last + 1].group == Some(g) {
        last += 1;
    }
    let mut h = DefaultHasher::new();
    src[infos[first].range.start..infos[last].range.end].hash(&mut h);
    let key = h.finish();
    if let Some(w) = view.table_widths.get(&key) {
        return w.clone();
    }
    let mut widths: Vec<Pixels> = Vec::new();
    for info in &infos[first..=last] {
        if !matches!(info.kind, LineKind::Table { .. }) {
            continue;
        }
        let display = markdown::display_line(src, info, false);
        let runs = runs_for(theme, &display, None);
        let m = metrics(theme, info, false);
        for (j, c) in info.cells.iter().enumerate() {
            let disp = display.to_display(c.start - info.range.start)
                ..display.to_display(c.end - info.range.start);
            let cell_runs = slice_runs(&runs, disp.clone());
            let text: gpui::SharedString = display.text[disp].to_string().into();
            let w = window
                .text_system()
                .shape_line(text, m.font_size, &cell_runs, None)
                .width;
            let w = (w + px(CELL_PAD * 2.)).max(px(48.));
            if j >= widths.len() {
                widths.push(w);
            } else if widths[j] < w {
                widths[j] = w;
            }
        }
    }
    if view.table_widths.len() > 256 {
        view.table_widths.clear();
    }
    view.table_widths.insert(key, widths.clone());
    widths
}

#[cfg(test)]
mod tests {
    use super::*;
    use rabbitdown_core::markdown::Analyzer;

    fn est(info: &LineInfo) -> Pixels {
        match info.kind {
            LineKind::Heading(_) => px(40.),
            LineKind::Blank => px(10.),
            _ => px(20.),
        }
    }

    #[test]
    fn incremental_sync_matches_full_rebuild() {
        let mut text = include_str!("../../../examples/sample.ja.md").to_string();
        let mut a = Analyzer::new();
        let mut inc = HeightIndex::default();
        let edits = ["x", "\n\n## 追加\n\n", "- [ ] t\n", "```\nc\n```\n"];
        for (n, e) in edits.iter().cycle().take(40).enumerate() {
            let pos = (n * 37) % text.len();
            let pos = (0..=pos).rev().find(|&p| text.is_char_boundary(p)).unwrap();
            text.insert_str(pos, e);
            let infos = a.analyze(&text);
            inc.sync(
                n as u64 + 1,
                a.seq(),
                a.last_change(),
                px(500.),
                &text,
                &infos,
                est,
            );
            // 計測値も差分側に記録しておく（キャッシュ経由の値が一致することを確認）
            if !infos.is_empty() {
                inc.record(0, false, 99.);
            }

            let mut full = HeightIndex {
                width: px(500.),
                measured: inc.measured.clone(),
                ..Default::default()
            };
            full.sync(0, 0, None, px(500.), &text, &infos, est);
            assert_eq!(inc.keys, full.keys, "keys differ after edit {n}");
            assert_eq!(inc.heights, full.heights, "heights differ after edit {n}");
        }
    }

    fn run(len: usize) -> TextRun {
        TextRun {
            len,
            font: font("x"),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    #[test]
    fn latin_segments_split_cjk() {
        assert_eq!(latin_segments("abc"), vec![(3, true)]);
        assert_eq!(latin_segments("書いた"), vec![(9, false)]);
        assert_eq!(
            latin_segments("Rust製です!"),
            vec![(4, true), (9, false), (1, true)]
        );
        assert_eq!(latin_segments("café"), vec![(5, true)]);
        assert_eq!(latin_segments(""), vec![(0, true)]);
    }

    #[test]
    fn slice_runs_cuts_ranges() {
        let runs = vec![run(3), run(4), run(2)];
        let lens = |v: Vec<TextRun>| v.iter().map(|r| r.len).collect::<Vec<_>>();
        assert_eq!(lens(slice_runs(&runs, 0..3)), vec![3]);
        assert_eq!(lens(slice_runs(&runs, 2..8)), vec![1, 4, 1]);
        assert_eq!(lens(slice_runs(&runs, 9..9)), vec![0]);
    }

    #[test]
    fn image_source_resolves_existing_local_files_only() {
        let dir = std::env::temp_dir().join(format!("rabbitdown-img-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"x").unwrap();
        let doc = dir.join("doc.md");
        assert_eq!(image_source(Some(&doc), "a.png"), Some(dir.join("a.png")));
        assert_eq!(image_source(Some(&doc), "missing.png"), None);
        assert_eq!(image_source(Some(&doc), "https://example.com/a.png"), None);
        let file_url = format!("file://{}", dir.join("a.png").display());
        assert_eq!(image_source(Some(&doc), &file_url), Some(dir.join("a.png")));
    }

    #[test]
    fn width_change_resets_measurements() {
        let text = "a\n\nb";
        let mut a = Analyzer::new();
        let infos = a.analyze(text);
        let mut h = HeightIndex::default();
        h.sync(1, a.seq(), a.last_change(), px(500.), text, &infos, est);
        h.record(0, false, 77.);
        assert_eq!(h.heights[0], 77.);
        h.sync(1, a.seq(), a.last_change(), px(300.), text, &infos, est);
        assert_eq!(h.heights[0], 20.);
    }
}
