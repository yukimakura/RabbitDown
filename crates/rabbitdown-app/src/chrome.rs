//! メニューバーとダイアログの描画。

use gpui::{
    AnyElement, Context, MouseButton, ParentElement, Window, deferred, div, prelude::*, px,
};

use crate::i18n::T;
use crate::menu::{self, Entry};
use crate::theme::Theme;
use crate::view::{EditorView, Modal};

const MENU_BAR_HEIGHT: f32 = 28.;

/// アプリ内メニューバー（macOS ではネイティブメニューを使うので表示しない）。
pub fn menu_bar(view: &EditorView, theme: &Theme, cx: &mut Context<EditorView>) -> AnyElement {
    let open = view.open_menu;
    let menus = menu::menus(view.lang);
    let mut bar = div()
        .flex()
        .flex_row()
        .h(px(MENU_BAR_HEIGHT))
        .px_2()
        .items_center()
        .bg(theme.status_bg)
        .border_b_1()
        .border_color(theme.rule)
        .text_size(px(13.));

    for (i, m) in menus.iter().enumerate() {
        let is_open = open == Some(i);
        let mut title = div()
            .id(("menu", i))
            .relative()
            .flex_shrink_0()
            .whitespace_nowrap()
            .px_3()
            .py_1()
            .rounded_sm()
            .cursor_pointer()
            .hover(|s| s.bg(theme.selection))
            .when(is_open, |d| d.bg(theme.selection))
            .child(m.title)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.open_menu = if this.open_menu == Some(i) {
                        None
                    } else {
                        Some(i)
                    };
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            // 別のメニューが開いているときは、マウスを乗せるだけで切り替える
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.open_menu.is_some() && this.open_menu != Some(i) {
                    this.open_menu = Some(i);
                    cx.notify();
                }
            }));

        if is_open {
            let mut dropdown = div()
                .absolute()
                .top(px(MENU_BAR_HEIGHT - 2.))
                .left_0()
                .min_w(px(260.))
                .py_1()
                .bg(theme.background)
                .border_1()
                .border_color(theme.rule)
                .rounded_md()
                .shadow_lg()
                .flex()
                .flex_col();
            for (j, e) in m.entries.iter().enumerate() {
                match e {
                    Entry::Separator => {
                        dropdown = dropdown.child(div().h(px(1.)).my_1().bg(theme.rule));
                    }
                    Entry::Item {
                        label, shortcut, ..
                    } => {
                        let shortcut = shortcut.map(menu::shortcut_label).unwrap_or_default();
                        dropdown = dropdown.child(
                            div()
                                .id(("menu-item", i * 100 + j))
                                .whitespace_nowrap()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .gap_6()
                                .px_3()
                                .py_1()
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.selection))
                                .child(label.clone())
                                .child(div().text_color(theme.muted).child(shortcut))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        if let Some(Entry::Item { action, .. }) =
                                            menu::menus(this.lang)
                                                .into_iter()
                                                .nth(i)
                                                .and_then(|m| m.entries.into_iter().nth(j))
                                        {
                                            this.run_menu_item(action(), window, cx);
                                        }
                                    }),
                                ),
                        );
                    }
                }
            }
            // 本文より手前に描画する
            title = title.child(deferred(dropdown).with_priority(1));
        }
        bar = bar.child(title);
    }
    bar.into_any_element()
}

/// ダイアログ（About・使い方・保存先入力）。
pub fn modal(
    view: &EditorView,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<EditorView>,
) -> Option<AnyElement> {
    let modal = view.modal.as_ref()?;
    let lang = view.lang;
    // ウィンドウが低くても閉じ方の案内まで見えるよう、高さを画面に合わせる
    let viewport_h = window.viewport_size().height;
    let top_pad = px(48.).min(viewport_h * 0.08);
    let card_max_h = (viewport_h - top_pad - px(24.)).max(px(160.));
    let list_max_h = (card_max_h - px(120.)).max(px(60.));
    let card = div()
        .bg(theme.background)
        .border_1()
        .border_color(theme.rule)
        .rounded_lg()
        .shadow_lg()
        .p_5()
        .flex()
        .flex_col()
        .gap_2();

    let content = match modal {
        Modal::About => card
            .w(px(440.))
            .items_center()
            .child(gpui::img(app_icon()).size(px(96.)))
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("RabbitDown"),
            )
            .child(
                div()
                    .text_color(theme.muted)
                    .child(lang.version(env!("CARGO_PKG_VERSION"))),
            )
            .child(div().child(lang.t(T::AppDescription)))
            .child(
                div()
                    .text_color(theme.muted)
                    .text_size(px(13.))
                    .child(lang.t(T::AppTech)),
            )
            .child(footer(theme, lang.t(T::CloseHint))),
        Modal::Shortcuts => {
            let mut list = div().flex().flex_col().gap_1().text_size(px(13.));
            for m in menu::menus(lang) {
                list = list.child(
                    div()
                        .mt_2()
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(m.title),
                );
                for e in m.entries {
                    if let Entry::Item {
                        label,
                        shortcut: Some(keys),
                        ..
                    } = e
                    {
                        list = list.child(row(theme, menu::shortcut_label(keys), label));
                    }
                }
            }
            list = list.child(
                div()
                    .mt_2()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(lang.t(T::SectionEditing)),
            );
            for (keys, desc) in menu::extra_shortcuts(lang) {
                list = list.child(row(theme, keys, desc.to_string()));
            }
            list = list
                .child(
                    div()
                        .mt_2()
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(lang.t(T::SectionDisplay)),
                )
                .child(div().child(lang.t(T::DisplayExplain)));
            card.w(px(620.))
                .max_h(card_max_h)
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(lang.t(T::Usage)),
                )
                .child(
                    div()
                        .id("shortcuts-scroll")
                        .overflow_y_scroll()
                        .max_h(list_max_h)
                        .child(list),
                )
                .child(footer(theme, lang.t(T::CloseHint)))
        }
        Modal::SavePath { input, error } => card
            .w(px(560.))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(lang.t(T::SaveAsTitle)),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.muted)
                    .child(lang.t(T::SaveAsPrompt)),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .border_1()
                    .border_color(theme.accent)
                    .rounded_sm()
                    .bg(theme.code_bg)
                    .font_family(theme.mono_font)
                    .child(format!("{input}▏")),
            )
            .when_some(error.clone(), |d, e| {
                d.child(div().text_size(px(13.)).text_color(gpui::red()).child(e))
            })
            .child(footer(theme, lang.t(T::SaveAsHint))),
    };

    Some(
        deferred(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .justify_center()
                .items_start()
                .pt(top_pad)
                .bg(gpui::hsla(0., 0., 0., 0.18))
                // 背景のクリックで閉じる
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.modal = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(content),
                ),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

fn row(theme: &Theme, keys: String, desc: String) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .gap_4()
        .child(
            div()
                .w(px(170.))
                .flex_shrink_0()
                .text_color(theme.accent)
                .font_family(theme.mono_font)
                .child(keys),
        )
        .child(div().child(desc))
}

fn footer(theme: &Theme, text: &'static str) -> impl IntoElement {
    div()
        .mt_2()
        .text_size(px(12.))
        .text_color(theme.muted)
        .child(text)
}

/// アプリアイコン（バイナリに埋め込み、一度だけ読み込む）。
pub fn app_icon() -> std::sync::Arc<gpui::Image> {
    static ICON: std::sync::OnceLock<std::sync::Arc<gpui::Image>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        std::sync::Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../../../assets/icons/rabbitdown-256.png").to_vec(),
        ))
    })
    .clone()
}
