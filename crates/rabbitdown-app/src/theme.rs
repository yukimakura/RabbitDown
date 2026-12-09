//! 色・フォント・サイズの定義。

use gpui::{Hsla, Pixels, hsla, px, rgb};

#[derive(Clone)]
pub struct Theme {
    pub background: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub selection: Hsla,
    pub cursor: Hsla,
    pub code_bg: Hsla,
    pub inline_code_bg: Hsla,
    pub quote_bar: Hsla,
    pub rule: Hsla,
    pub status_bg: Hsla,
    pub status_text: Hsla,
    pub scrollbar: Hsla,
    pub marked_underline: Hsla,

    pub body_font: &'static str,
    /// 斜体用（本文フォントに斜体がない環境向け。和文はフォールバックに任せる）
    pub italic_font: &'static str,
    pub mono_font: &'static str,
    pub font_size: Pixels,
    /// 行の高さ（フォントサイズに対する倍率）
    pub line_height_ratio: f32,
    /// 本文の最大幅
    pub max_content_width: Pixels,
}

impl Theme {
    pub fn light(fonts: crate::fonts::AppFonts) -> Self {
        Self {
            background: rgb(0xffffff).into(),
            text: rgb(0x24292f).into(),
            muted: rgb(0x8c959f).into(),
            accent: rgb(0x0969da).into(),
            selection: hsla(212. / 360., 0.92, 0.45, 0.22),
            cursor: rgb(0x0969da).into(),
            code_bg: rgb(0xf6f8fa).into(),
            inline_code_bg: hsla(210. / 360., 0.2, 0.5, 0.12),
            quote_bar: rgb(0xd0d7de).into(),
            rule: rgb(0xd8dee4).into(),
            status_bg: rgb(0xf6f8fa).into(),
            status_text: rgb(0x57606a).into(),
            scrollbar: hsla(0., 0., 0.4, 0.25),
            marked_underline: rgb(0x24292f).into(),
            body_font: fonts.body,
            italic_font: fonts.italic,
            mono_font: fonts.mono,
            font_size: px(16.),
            line_height_ratio: 1.7,
            max_content_width: px(860.),
        }
    }

    /// 見出しレベルに応じたフォントサイズ倍率。
    pub fn heading_scale(level: u8) -> f32 {
        match level {
            1 => 2.0,
            2 => 1.6,
            3 => 1.3,
            4 => 1.15,
            _ => 1.0,
        }
    }
}
