//! RabbitDown — 書いたその場で整形表示される、高速な Markdown エディタ。

// Windows のリリースビルドではコンソールウィンドウを出さない
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod chrome;
mod element;
mod fonts;
mod i18n;
mod layout;
mod links;
mod locale_format;
mod menu;
mod palette;
mod plugins;
mod settings;
mod theme;
mod view;
#[cfg(test)]
mod view_tests;

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    App, Application, Bounds, Focusable, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions,
    prelude::*, px, size,
};
use rabbitdown_plugin_api::Registry;

use view::*;

fn key_bindings() -> Vec<KeyBinding> {
    let ctx = Some("Editor");
    let mut v = vec![
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("shift-backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("shift-up", SelectUp, ctx),
        KeyBinding::new("shift-down", SelectDown, ctx),
        KeyBinding::new("pageup", PageUp, ctx),
        KeyBinding::new("pagedown", PageDown, ctx),
        KeyBinding::new("enter", Newline, ctx),
        KeyBinding::new("shift-enter", Newline, ctx),
        KeyBinding::new("tab", Indent, ctx),
        KeyBinding::new("shift-tab", Outdent, ctx),
        KeyBinding::new("secondary-a", SelectAll, ctx),
        KeyBinding::new("secondary-z", Undo, ctx),
        KeyBinding::new("secondary-shift-z", Redo, ctx),
        KeyBinding::new("secondary-c", Copy, ctx),
        KeyBinding::new("secondary-x", Cut, ctx),
        KeyBinding::new("secondary-v", Paste, ctx),
        KeyBinding::new("secondary-b", Bold, ctx),
        KeyBinding::new("secondary-i", Italic, ctx),
        KeyBinding::new("secondary-e", InlineCode, ctx),
        KeyBinding::new("secondary-s", Save, ctx),
        KeyBinding::new("secondary-shift-s", SaveAs, ctx),
        KeyBinding::new("secondary-o", Open, ctx),
        KeyBinding::new("secondary-q", Quit, None),
        KeyBinding::new("secondary-shift-p", TogglePalette, ctx),
        KeyBinding::new("f1", ShowShortcuts, ctx),
        KeyBinding::new("secondary-n", NewFile, ctx),
        KeyBinding::new("escape", Cancel, ctx),
        // コマンドパレット表示中（ここにないキーは本文に効かない）
        KeyBinding::new("backspace", Backspace, Some("Overlay")),
        KeyBinding::new("secondary-backspace", DeleteWordLeft, Some("Overlay")),
        KeyBinding::new("enter", Newline, Some("Overlay")),
        KeyBinding::new("up", Up, Some("Overlay")),
        KeyBinding::new("down", Down, Some("Overlay")),
        KeyBinding::new("escape", Cancel, Some("Overlay")),
        KeyBinding::new("secondary-shift-p", TogglePalette, Some("Overlay")),
        KeyBinding::new("f1", ShowShortcuts, Some("Overlay")),
    ];
    #[cfg(target_os = "macos")]
    v.extend([
        KeyBinding::new("alt-left", WordLeft, ctx),
        KeyBinding::new("alt-right", WordRight, ctx),
        KeyBinding::new("alt-shift-left", SelectWordLeft, ctx),
        KeyBinding::new("alt-shift-right", SelectWordRight, ctx),
        KeyBinding::new("alt-backspace", DeleteWordLeft, ctx),
        KeyBinding::new("alt-delete", DeleteWordRight, ctx),
        KeyBinding::new("cmd-left", LineStart, ctx),
        KeyBinding::new("cmd-right", LineEnd, ctx),
        KeyBinding::new("cmd-shift-left", SelectLineStart, ctx),
        KeyBinding::new("cmd-shift-right", SelectLineEnd, ctx),
        KeyBinding::new("cmd-up", DocStart, ctx),
        KeyBinding::new("cmd-down", DocEnd, ctx),
        KeyBinding::new("cmd-shift-up", SelectDocStart, ctx),
        KeyBinding::new("cmd-shift-down", SelectDocEnd, ctx),
        KeyBinding::new("ctrl-a", LineStart, ctx),
        KeyBinding::new("ctrl-e", LineEnd, ctx),
        KeyBinding::new("home", DocStart, ctx),
        KeyBinding::new("end", DocEnd, ctx),
    ]);
    #[cfg(not(target_os = "macos"))]
    v.extend([
        KeyBinding::new("ctrl-left", WordLeft, ctx),
        KeyBinding::new("ctrl-right", WordRight, ctx),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, ctx),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, ctx),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, ctx),
        KeyBinding::new("ctrl-delete", DeleteWordRight, ctx),
        KeyBinding::new("home", LineStart, ctx),
        KeyBinding::new("end", LineEnd, ctx),
        KeyBinding::new("shift-home", SelectLineStart, ctx),
        KeyBinding::new("shift-end", SelectLineEnd, ctx),
        KeyBinding::new("ctrl-home", DocStart, ctx),
        KeyBinding::new("ctrl-end", DocEnd, ctx),
        KeyBinding::new("ctrl-shift-home", SelectDocStart, ctx),
        KeyBinding::new("ctrl-shift-end", SelectDocEnd, ctx),
        KeyBinding::new("ctrl-y", Redo, ctx),
    ]);
    v
}

/// 表示言語を切り替える（すべてのウィンドウに反映し、設定に保存する）。
pub(crate) fn set_language(lang: i18n::Lang, cx: &mut App) {
    cx.set_global(lang);
    #[cfg(target_os = "macos")]
    cx.set_menus(menu::native_menus(lang));
    // テストでは設定ファイルを書き換えない
    if !cfg!(test) {
        let mut s = settings::Settings::load();
        s.set("language", lang.code());
        if let Err(e) = s.save() {
            log::warn!("設定を保存できませんでした: {e}");
        }
    }
}

fn main() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,naga=warn,blade_graphics=warn"),
    )
    .init();

    let path: Option<PathBuf> = std::env::args_os().nth(1).map(PathBuf::from);

    Application::new().run(move |cx: &mut App| {
        fonts::init(cx);
        let saved = settings::Settings::load();
        let lang = i18n::Lang::detect(saved.get("language"));
        log::info!("language: {}", lang.code());
        cx.set_global(lang);
        cx.bind_keys(key_bindings());
        #[cfg(target_os = "macos")]
        cx.set_menus(menu::native_menus(lang));
        // 最後のウィンドウを閉じたら終了する（Linux/Windows では自動で終了しないため）
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let mut registry = Registry::new();
        for p in plugins::builtin() {
            if let Err(e) = registry.register(p) {
                log::warn!("{e}");
            }
        }
        let registry = Rc::new(registry);

        let bounds = Bounds::centered(None, size(px(1000.), px(760.)), cx);
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("RabbitDown".into()),
                        ..Default::default()
                    }),
                    app_id: Some("rabbitdown".into()),
                    ..Default::default()
                },
                |_, cx| {
                    cx.new(|cx| {
                        let mut view = EditorView::new(registry.clone(), cx);
                        if let Some(p) = path.clone() {
                            view.open_initial(p, cx);
                        }
                        view.start_typing_bench(cx);
                        view
                    })
                },
            )
            .expect("failed to open window");

        window
            .update(cx, |view, window, cx| {
                window.focus(&view.focus_handle(cx));
                cx.activate(true);
                // ウィンドウを閉じる前に未保存の変更を確認する
                let entity = cx.entity();
                window.on_window_should_close(cx, move |window, cx| {
                    let (dirty, confirmed) = {
                        let v = entity.read(cx);
                        (v.is_dirty(), v.closing_confirmed)
                    };
                    if !dirty || confirmed {
                        return true;
                    }
                    entity.update(cx, |view, cx| {
                        view.confirm_discard(window, cx, |view, window, _| {
                            view.closing_confirmed = true;
                            window.remove_window();
                        });
                    });
                    false
                });
            })
            .ok();
    });
}
