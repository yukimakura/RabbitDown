//! GPUI に依存しないレイアウト計算（単体テスト可能な部分）。
//!
//! 単位はすべて論理ピクセルの f32。

/// 行の高さ一覧とスクロール位置から、描画すべき行範囲を求める。
/// 戻り値: (最初の行, その行の上端y, 終端行（含まない）)
pub fn visible_range(heights: &[f32], scroll_top: f32, viewport: f32) -> (usize, f32, usize) {
    let mut y = 0.0;
    let mut first = heights.len();
    let mut first_y = 0.0;
    for (i, h) in heights.iter().enumerate() {
        if y + h > scroll_top {
            first = i;
            first_y = y;
            break;
        }
        y += h;
    }
    if first == heights.len() {
        // 全行がスクロール位置より上（末尾までスクロール済み）
        return (heights.len(), y, heights.len());
    }
    let bottom = scroll_top + viewport;
    let mut end = first;
    let mut y2 = first_y;
    while end < heights.len() && y2 < bottom {
        y2 += heights[end];
        end += 1;
    }
    (first, first_y, end)
}

/// 指定行の上端y（先頭からの累積）。
pub fn line_top(heights: &[f32], line: usize) -> f32 {
    heights[..line.min(heights.len())].iter().sum()
}

/// 範囲 [top, top+height) が見えるようにスクロール位置を調整する。
pub fn reveal(scroll_top: f32, viewport: f32, top: f32, height: f32, margin: f32) -> f32 {
    if top - margin < scroll_top {
        (top - margin).max(0.0)
    } else if top + height + margin > scroll_top + viewport {
        // 行が画面より高い場合は上端を合わせる
        if height + 2.0 * margin > viewport {
            (top - margin).max(0.0)
        } else {
            top + height + margin - viewport
        }
    } else {
        scroll_top
    }
}

/// スクロール位置を [0, 最大] に収める。末尾は画面の半分まで余白を許す。
pub fn clamp_scroll(scroll_top: f32, content_height: f32, viewport: f32) -> f32 {
    let max = (content_height - viewport * 0.5).max(0.0);
    scroll_top.clamp(0.0, max)
}

/// 選択範囲の矩形（x, y, w, h）を表示行ごとに求める。
/// `start`/`end` は折り返し行内の (x, 行上端y)。
pub fn selection_rects(
    start: (f32, f32),
    end: (f32, f32),
    row_height: f32,
    width: f32,
    extend_end: bool,
) -> Vec<(f32, f32, f32, f32)> {
    let mut rects = Vec::new();
    let newline_w = if extend_end { 6.0 } else { 0.0 };
    if (start.1 - end.1).abs() < 0.5 {
        let w = (end.0 - start.0).max(0.0) + newline_w;
        if w > 0.0 {
            rects.push((start.0, start.1, w, row_height));
        }
        return rects;
    }
    rects.push((start.0, start.1, (width - start.0).max(0.0), row_height));
    let mut y = start.1 + row_height;
    while y + 0.5 < end.1 {
        rects.push((0.0, y, width, row_height));
        y += row_height;
    }
    let w = end.0 + newline_w;
    if w > 0.0 {
        rects.push((0.0, end.1, w, row_height));
    }
    rects
}

/// スクロールバーのつまみ (上端y, 高さ)。不要なら None。
pub fn scrollbar_thumb(scroll_top: f32, content_height: f32, viewport: f32) -> Option<(f32, f32)> {
    if content_height <= viewport || viewport <= 0.0 {
        return None;
    }
    let h = (viewport * viewport / content_height)
        .max(24.0)
        .min(viewport);
    let max_scroll = content_height - viewport;
    let t = (scroll_top / max_scroll).clamp(0.0, 1.0);
    Some((t * (viewport - h), h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_range_basic() {
        let h = [10.0; 10];
        assert_eq!(visible_range(&h, 0.0, 25.0), (0, 0.0, 3));
        assert_eq!(visible_range(&h, 15.0, 20.0), (1, 10.0, 4));
        assert_eq!(visible_range(&h, 1000.0, 20.0), (10, 100.0, 10));
        assert_eq!(visible_range(&[], 0.0, 20.0), (0, 0.0, 0));
    }

    #[test]
    fn visible_range_variable_heights() {
        let h = [40.0, 10.0, 10.0, 30.0];
        assert_eq!(visible_range(&h, 45.0, 10.0), (1, 40.0, 3));
    }

    #[test]
    fn line_top_sums() {
        assert_eq!(line_top(&[1.0, 2.0, 3.0], 2), 3.0);
        assert_eq!(line_top(&[1.0, 2.0], 9), 3.0);
    }

    #[test]
    fn reveal_scrolls_minimally() {
        // 既に見えている
        assert_eq!(reveal(100.0, 200.0, 150.0, 20.0, 10.0), 100.0);
        // 上に隠れている
        assert_eq!(reveal(100.0, 200.0, 50.0, 20.0, 10.0), 40.0);
        // 下に隠れている
        assert_eq!(reveal(0.0, 200.0, 300.0, 20.0, 10.0), 130.0);
        // 画面より高い行は上端合わせ
        assert_eq!(reveal(0.0, 100.0, 300.0, 500.0, 10.0), 290.0);
        assert_eq!(reveal(0.0, 100.0, 5.0, 10.0, 10.0), 0.0);
    }

    #[test]
    fn clamp() {
        assert_eq!(clamp_scroll(-5.0, 1000.0, 200.0), 0.0);
        assert_eq!(clamp_scroll(5000.0, 1000.0, 200.0), 900.0);
        assert_eq!(clamp_scroll(50.0, 50.0, 200.0), 0.0);
    }

    #[test]
    fn selection_single_and_multi_row() {
        assert_eq!(
            selection_rects((10.0, 0.0), (30.0, 0.0), 20.0, 100.0, false),
            vec![(10.0, 0.0, 20.0, 20.0)]
        );
        let r = selection_rects((10.0, 0.0), (30.0, 40.0), 20.0, 100.0, true);
        assert_eq!(
            r,
            vec![
                (10.0, 0.0, 90.0, 20.0),
                (0.0, 20.0, 100.0, 20.0),
                (0.0, 40.0, 36.0, 20.0)
            ]
        );
        // 空行で改行だけ選択
        assert_eq!(
            selection_rects((0.0, 0.0), (0.0, 0.0), 20.0, 100.0, true),
            vec![(0.0, 0.0, 6.0, 20.0)]
        );
    }

    #[test]
    fn thumb() {
        assert_eq!(scrollbar_thumb(0.0, 100.0, 200.0), None);
        assert_eq!(scrollbar_thumb(0.0, 400.0, 200.0), Some((0.0, 100.0)));
        assert_eq!(scrollbar_thumb(200.0, 400.0, 200.0), Some((100.0, 100.0)));
    }
}
