//! フォントの選択と、同梱フォントの登録。
//!
//! Linux は環境によって日本語フォントの有無や太字の有無がまちまちなため、
//! 本文用に Noto Sans JP（Regular / Bold）と、斜体用に Noto Sans Italic を
//! 実行ファイルに同梱して常にそれを使う（SIL Open Font License 1.1、`assets/fonts/OFL.txt`）。
//! macOS / Windows は OS 標準の日本語フォントを使う。

use gpui::{App, Global};

/// 使うフォントファミリ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppFonts {
    pub body: &'static str,
    pub italic: &'static str,
    pub mono: &'static str,
}

impl Global for AppFonts {}

/// 同梱フォントのファミリ名
#[cfg(target_os = "linux")]
const EMBEDDED_BODY: &str = "Noto Sans JP";
#[cfg(target_os = "linux")]
const EMBEDDED_ITALIC: &str = "Noto Sans";

/// 等幅フォントの候補（Linux）。GPUI の代替フォント一覧に含まれない名前だけを並べる
/// （代替フォント名は未インストールでも一覧に出てくるため、存在確認に使えない）。
#[cfg(target_os = "linux")]
const MONO_CANDIDATES: &[&str] = &[
    "Noto Sans Mono CJK JP",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Ubuntu Mono",
];

/// 利用可能なフォント名の一覧から使うフォントを決める。
pub fn choose(available: &[String]) -> AppFonts {
    #[cfg(target_os = "linux")]
    {
        let has = |name: &str| available.iter().any(|a| a == name);
        // 等幅が見つからなければ本文フォントで代用する（和文を含むコードでも表示できる）
        let mono = MONO_CANDIDATES
            .iter()
            .copied()
            .find(|m| has(m))
            .unwrap_or(EMBEDDED_BODY);
        AppFonts {
            body: EMBEDDED_BODY,
            italic: EMBEDDED_ITALIC,
            mono,
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = available;
        AppFonts {
            body: "Hiragino Sans",
            italic: "Helvetica Neue",
            mono: "Menlo",
        }
    }
    #[cfg(target_os = "windows")]
    {
        let _ = available;
        AppFonts {
            body: "Yu Gothic UI",
            italic: "Segoe UI",
            mono: "Consolas",
        }
    }
}

/// 同梱フォントを登録し、使うフォントを決めてグローバルに保存する。
pub fn init(cx: &mut App) {
    #[cfg(target_os = "linux")]
    {
        let fonts: Vec<std::borrow::Cow<'static, [u8]>> = vec![
            include_bytes!("../../../assets/fonts/NotoSansJP-Regular.otf")
                .as_slice()
                .into(),
            include_bytes!("../../../assets/fonts/NotoSansJP-Bold.otf")
                .as_slice()
                .into(),
            include_bytes!("../../../assets/fonts/NotoSans-Italic.ttf")
                .as_slice()
                .into(),
        ];
        if let Err(e) = cx.text_system().add_fonts(fonts) {
            log::error!("同梱フォントを登録できませんでした: {e}");
        }
    }
    let available = cx.text_system().all_font_names();
    let fonts = choose(&available);
    log::info!("fonts: {fonts:?}");
    cx.set_global(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_prefers_embedded_body_and_installed_mono() {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let f = choose(&names(&[
            "Noto Sans JP",
            "DejaVu Sans Mono",
            "Noto Sans CJK JP",
        ]));
        assert_eq!(f.body, "Noto Sans JP");
        assert_eq!(f.italic, "Noto Sans");
        assert_eq!(f.mono, "DejaVu Sans Mono");
        // 等幅がなければ本文フォントで代用
        let f = choose(&names(&["Noto Sans JP"]));
        assert_eq!(f.mono, "Noto Sans JP");
        // 候補の優先順位
        let f = choose(&names(&["Ubuntu Mono", "Noto Sans Mono CJK JP"]));
        assert_eq!(f.mono, "Noto Sans Mono CJK JP");
    }
}
