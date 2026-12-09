//! EditorView の結合テスト（GPUI のテスト用プラットフォーム上で動かす）。
//!
//! テスト用プラットフォームの文字描画はダミーなので、座標に依存する検証
//! （クリック位置など）はここでは行わない。

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{Entity, EntityInputHandler, Focusable, TestAppContext, VisualTestContext};
use rabbitdown_plugin_api::Registry;

use crate::view::{EditorView, Modal, resolve_save_path};

fn setup(cx: &mut TestAppContext) -> (Entity<EditorView>, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.bind_keys(crate::key_bindings());
        // 既存のテストは日本語の文言で書いているため日本語にする
        cx.set_global(crate::i18n::Lang::Ja);
    });
    let mut registry = Registry::new();
    for p in crate::plugins::builtin() {
        registry.register(p).unwrap();
    }
    let registry = Rc::new(registry);
    let (view, cx) = cx.add_window_view(|_, cx| EditorView::new(registry, cx));
    cx.update(|window, cx| window.focus(&view.focus_handle(cx)));
    cx.run_until_parked();
    (view, cx)
}

fn text(view: &Entity<EditorView>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.state.text())
}

fn temp_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rabbitdown-test-{}-{}", std::process::id(), name));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[gpui::test]
fn typing_enter_backspace_undo(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("- a");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(&view, cx), "- a\n- ");
    // 空の項目で Enter するとリスト終了
    cx.simulate_keystrokes("enter");
    assert_eq!(text(&view, cx), "- a\n");
    cx.simulate_input("bc");
    cx.simulate_keystrokes("backspace");
    assert_eq!(text(&view, cx), "- a\nb");
    cx.simulate_keystrokes("ctrl-z");
    assert_ne!(text(&view, cx), "- a\nb");
    cx.simulate_keystrokes("ctrl-shift-z");
    assert_eq!(text(&view, cx), "- a\nb");
}

#[gpui::test]
fn selection_and_bold_shortcut(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("abc");
    cx.simulate_keystrokes("shift-left shift-left ctrl-b");
    assert_eq!(text(&view, cx), "a**bc**");
    cx.simulate_keystrokes("ctrl-a backspace");
    assert_eq!(text(&view, cx), "");
}

#[gpui::test]
fn clipboard_copy_paste(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("hello");
    cx.simulate_keystrokes("ctrl-a ctrl-c right ctrl-v");
    assert_eq!(text(&view, cx), "hellohello");
    cx.simulate_keystrokes("ctrl-a ctrl-x");
    assert_eq!(text(&view, cx), "");
    assert_eq!(
        cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("hellohello")
    );
}

#[gpui::test]
fn ime_composition_commit_and_single_undo(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "k", None, window, cx);
            v.replace_and_mark_text_in_range(None, "か", None, window, cx);
            v.replace_and_mark_text_in_range(None, "漢字", Some(0..2), window, cx);
            assert_eq!(v.marked_text_range(window, cx), Some(0..2));
            v.replace_text_in_range(None, "漢字", window, cx);
            assert_eq!(v.marked_text_range(window, cx), None);
        })
    });
    assert_eq!(text(&view, cx), "漢字");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(text(&view, cx), "");
}

#[gpui::test]
fn ime_utf16_ranges_with_surrogates(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_text_in_range(None, "𝄞a", window, cx);
            // 𝄞 は UTF-16 で2単位
            let sel = v.selected_text_range(false, window, cx).unwrap();
            assert_eq!(sel.range, 3..3);
            let mut actual = None;
            let t = v.text_for_range(2..3, &mut actual, window, cx);
            assert_eq!(t.as_deref(), Some("a"));
            // 範囲指定の置換
            v.replace_text_in_range(Some(0..2), "x", window, cx);
        })
    });
    assert_eq!(text(&view, cx), "xa");
}

#[gpui::test]
fn load_preserves_crlf_and_bom_on_save(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    let path = temp_path("crlf.md");
    std::fs::write(&path, "\u{feff}a\r\nb\r\n").unwrap();
    view.update(cx, |v, cx| v.load(path.clone(), cx));
    assert_eq!(text(&view, cx), "a\nb\n");
    cx.simulate_keystrokes("ctrl-end");
    cx.simulate_input("c");
    cx.simulate_keystrokes("ctrl-s");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        "\u{feff}a\r\nb\r\nc".as_bytes()
    );
    assert!(!view.read_with(cx, |v, _| v.is_dirty()));
}

#[gpui::test]
fn failed_load_keeps_document_and_path(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    let good = temp_path("good.md");
    std::fs::write(&good, "keep").unwrap();
    view.update(cx, |v, cx| v.load(good.clone(), cx));
    let bad = temp_path("sjis.md");
    std::fs::write(&bad, [0x82u8, 0xa0]).unwrap();
    view.update(cx, |v, cx| v.load(bad.clone(), cx));
    assert_eq!(text(&view, cx), "keep");
    // 保存しても読めなかったファイルは上書きされない
    cx.simulate_input("!");
    cx.simulate_keystrokes("ctrl-s");
    assert_eq!(std::fs::read(&bad).unwrap(), vec![0x82, 0xa0]);
    assert_eq!(std::fs::read_to_string(&good).unwrap(), "!keep");
}

#[gpui::test]
fn loading_unedited_document_refreshes_snapshot(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    let a = temp_path("a.md");
    let b = temp_path("b.md");
    std::fs::write(&a, "# A").unwrap();
    std::fs::write(&b, "# B").unwrap();
    view.update(cx, |v, cx| v.load(a.clone(), cx));
    cx.run_until_parked();
    let first = view.update(cx, |v, _| v.snapshot().0);
    assert_eq!(first.as_str(), "# A");
    view.update(cx, |v, cx| v.load(b.clone(), cx));
    let second = view.update(cx, |v, _| v.snapshot().0);
    assert_eq!(second.as_str(), "# B");
}

#[gpui::test]
fn open_with_unsaved_changes_asks_first(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("unsaved");
    cx.simulate_keystrokes("ctrl-o");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("キャンセル");
    cx.run_until_parked();
    assert_eq!(text(&view, cx), "unsaved");
    assert!(view.read_with(cx, |v, _| v.is_dirty()));
}

#[gpui::test]
fn confirm_discard_runs_immediately_when_clean_and_after_answer_when_dirty(
    cx: &mut TestAppContext,
) {
    use std::cell::Cell;
    let (view, cx) = setup(cx);
    let ran = Rc::new(Cell::new(0));

    let r = ran.clone();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.confirm_discard(window, cx, move |_, _, _| r.set(r.get() + 1))
        })
    });
    assert_eq!(ran.get(), 1);
    assert!(!cx.has_pending_prompt());

    cx.simulate_input("x");
    let r = ran.clone();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.confirm_discard(window, cx, move |_, _, _| r.set(r.get() + 1))
        })
    });
    assert_eq!(ran.get(), 1);
    cx.simulate_prompt_answer("破棄して続ける");
    cx.run_until_parked();
    assert_eq!(ran.get(), 2);
}

#[gpui::test]
fn palette_filters_and_runs_plugin_command(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("abc");
    cx.simulate_keystrokes("ctrl-shift-p");
    assert!(view.read_with(cx, |v, _| v.palette.is_some()));
    // パレット入力中の文字は本文に入らない
    cx.simulate_input("word");
    assert_eq!(text(&view, cx), "abc");
    assert_eq!(
        view.read_with(cx, |v, _| v.palette.as_ref().unwrap().query.clone()),
        "word"
    );
    let first = view.read_with(cx, |v, _| {
        v.palette
            .as_ref()
            .unwrap()
            .selected_command()
            .map(|c| c.title)
    });
    assert_eq!(first.as_deref(), Some("Word Count: 文字数を数える"));
    cx.simulate_keystrokes("enter");
    assert!(view.read_with(cx, |v, _| v.palette.is_none()));
    assert_eq!(
        view.read_with(cx, |v, _| v.status_text()),
        Some("3文字（空白除く）・1行".to_string())
    );
}

#[gpui::test]
fn palette_runs_builtin_and_escape_closes(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("abc");
    cx.simulate_keystrokes("ctrl-a ctrl-shift-p");
    cx.simulate_input("太字");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(&view, cx), "**abc**");
    cx.simulate_keystrokes("ctrl-shift-p escape");
    assert!(view.read_with(cx, |v, _| v.palette.is_none()));
    // パレットを閉じた後は通常どおり入力できる
    cx.simulate_keystrokes("ctrl-end");
    cx.simulate_input("!");
    assert_eq!(text(&view, cx), "**abc**!");
}

#[gpui::test]
fn open_link_at_offset(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("x ");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_text_in_range(None, "[site](https://example.com)", window, cx);
            assert!(!v.open_link_at(0, window, cx));
            assert!(v.open_link_at(4, window, cx));
        })
    });
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com"));
}

#[gpui::test]
fn open_relative_markdown_link_loads_file(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    let index = temp_path("index.md");
    let other = index.parent().unwrap().join("other.md");
    std::fs::write(&index, "[next](other.md)").unwrap();
    std::fs::write(&other, "# Other").unwrap();
    view.update(cx, |v, cx| v.load(index.clone(), cx));
    cx.update(|window, cx| view.update(cx, |v, cx| assert!(v.open_link_at(2, window, cx))));
    cx.run_until_parked();
    assert_eq!(text(&view, cx), "# Other");
}

#[gpui::test]
fn palette_blocks_editor_shortcuts(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("abc");
    cx.simulate_keystrokes("left ctrl-shift-p");
    cx.simulate_keystrokes("delete tab ctrl-v ctrl-z ctrl-b ctrl-a left right ctrl-e");
    assert_eq!(text(&view, cx), "abc");
    // 閉じた後はエディタのショートカットが効く
    cx.simulate_keystrokes("escape delete");
    assert_eq!(text(&view, cx), "ab");
}

#[test]
fn save_path_resolution() {
    let dir = temp_path("x").parent().unwrap().to_path_buf();
    assert_eq!(
        resolve_save_path("note", Some(&dir)),
        Ok(dir.join("note.md"))
    );
    assert_eq!(
        resolve_save_path(" a.txt ", Some(&dir)),
        Ok(dir.join("a.txt"))
    );
    assert!(resolve_save_path("", Some(&dir)).is_err());
    assert!(resolve_save_path("nope/dir/a.md", Some(&dir)).is_err());
    assert!(resolve_save_path(dir.to_str().unwrap(), None).is_err());
}

#[gpui::test]
fn new_file_resets_when_clean_and_asks_when_dirty(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    let path = temp_path("new.md");
    std::fs::write(&path, "old").unwrap();
    view.update(cx, |v, cx| v.load(path.clone(), cx));
    cx.simulate_keystrokes("ctrl-n");
    assert_eq!(text(&view, cx), "");
    assert_eq!(view.read_with(cx, |v, _| v.path.clone()), None);

    cx.simulate_input("draft");
    cx.simulate_keystrokes("ctrl-n");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("キャンセル");
    cx.run_until_parked();
    assert_eq!(text(&view, cx), "draft");
}

#[gpui::test]
fn save_as_uses_platform_dialog(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    let path = temp_path("saved-as.md");
    cx.simulate_input("hello");
    cx.simulate_keystrokes("ctrl-shift-s");
    let p = path.clone();
    cx.simulate_new_path_selection(move |_| Some(p));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello");
    assert_eq!(view.read_with(cx, |v, _| v.path.clone()), Some(path));
}

#[gpui::test]
fn save_path_dialog_writes_file_and_validates(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("body");
    let dir = temp_path("y").parent().unwrap().to_path_buf();
    view.update(cx, |v, cx| {
        v.show_modal(
            Modal::SavePath {
                input: String::new(),
                error: None,
            },
            cx,
        )
    });
    // 空のまま Enter するとエラー表示
    cx.simulate_keystrokes("enter");
    assert!(view.read_with(cx, |v, _| matches!(
        v.modal,
        Some(Modal::SavePath { error: Some(_), .. })
    )));
    // 入力中の文字は本文に入らず、ショートカットも効かない
    let target = dir.join("from-dialog");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_text_in_range(None, target.to_str().unwrap(), window, cx)
        })
    });
    cx.simulate_keystrokes("ctrl-a delete");
    assert_eq!(text(&view, cx), "body");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.modal.is_none()));
    assert_eq!(
        std::fs::read_to_string(dir.join("from-dialog.md")).unwrap(),
        "body"
    );
}

#[gpui::test]
fn menu_item_dispatches_action_and_help_dialogs_close(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    cx.simulate_input("abc");
    cx.simulate_keystrokes("ctrl-a");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.open_menu = Some(1);
            v.run_menu_item(Box::new(crate::view::Bold), window, cx);
        })
    });
    assert_eq!(text(&view, cx), "**abc**");
    assert!(view.read_with(cx, |v, _| v.open_menu.is_none()));

    cx.simulate_keystrokes("f1");
    assert!(view.read_with(cx, |v, _| matches!(v.modal, Some(Modal::Shortcuts))));
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |v, _| v.modal.is_none()));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.run_menu_item(Box::new(crate::view::ShowAbout), window, cx)
        })
    });
    assert!(view.read_with(cx, |v, _| matches!(v.modal, Some(Modal::About))));
    cx.simulate_keystrokes("enter");
    assert!(view.read_with(cx, |v, _| v.modal.is_none()));
    assert_eq!(text(&view, cx), "**abc**");
}

#[gpui::test]
fn ctrl_backspace_removes_path_segment(cx: &mut TestAppContext) {
    let (view, cx) = setup(cx);
    view.update(cx, |v, cx| {
        v.show_modal(
            Modal::SavePath {
                input: "/a/b/c.md".into(),
                error: None,
            },
            cx,
        )
    });
    let input = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| match &v.modal {
            Some(Modal::SavePath { input, .. }) => input.clone(),
            _ => panic!("dialog closed"),
        })
    };
    cx.simulate_keystrokes("ctrl-backspace");
    assert_eq!(input(cx), "/a/b/");
    cx.simulate_keystrokes("ctrl-backspace");
    assert_eq!(input(cx), "/a/");
}

#[gpui::test]
fn switching_language_updates_ui_texts(cx: &mut TestAppContext) {
    use crate::i18n::{Lang, T};
    let (view, cx) = setup(cx);
    assert_eq!(view.read_with(cx, |v, _| v.title()), "無題 — RabbitDown");
    // メニュー（ヘルプ → English）から切り替える
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.run_menu_item(Box::new(crate::view::SetLanguageEn), window, cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.lang), Lang::En);
    assert_eq!(
        view.read_with(cx, |v, _| v.title()),
        "Untitled — RabbitDown"
    );
    // パレットのコマンド名とプラグインのコマンド名も英語になる
    let titles: Vec<String> = view.read_with(cx, |v, _| {
        v.commands().into_iter().map(|c| c.title).collect()
    });
    assert!(titles.contains(&"Save As".to_string()));
    assert!(titles.contains(&"Word Count: Count characters".to_string()));
    assert!(titles.contains(&"Language: 日本語".to_string()));
    // パレットから日本語に戻す
    cx.simulate_keystrokes("ctrl-shift-p");
    cx.simulate_input("language: ");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_text_in_range(None, "日本語", window, cx)
        })
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.lang), Lang::Ja);
    assert_eq!(view.read_with(cx, |v, _| v.lang.t(T::MenuFile)), "ファイル");
}

#[test]
fn save_path_errors_are_localized() {
    use crate::i18n::Lang;
    let err = resolve_save_path("", None).unwrap_err();
    assert_eq!(err.message(Lang::En), "Enter a file name");
    assert_eq!(err.message(Lang::Ja), "ファイル名を入力してください");
}
