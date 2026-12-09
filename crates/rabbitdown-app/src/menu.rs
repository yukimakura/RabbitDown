//! メニューの定義（アプリ内メニューバーと macOS のネイティブメニューで共用）。

use gpui::Action;

use crate::view::*;

/// メニュー項目。
pub enum Entry {
    Item {
        label: &'static str,
        /// 実行するアクションを作る（`Box<dyn Action>` は複製できないため関数で持つ）
        action: fn() -> Box<dyn Action>,
        /// キー割り当て（GPUI の表記。表示用、`key_bindings()` と一致することをテストで確認）
        shortcut: Option<&'static str>,
    },
    Separator,
}

pub struct MenuDef {
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

fn item(
    label: &'static str,
    action: fn() -> Box<dyn Action>,
    shortcut: Option<&'static str>,
) -> Entry {
    Entry::Item {
        label,
        action,
        shortcut,
    }
}

pub fn menus() -> Vec<MenuDef> {
    vec![
        MenuDef {
            title: "ファイル",
            entries: vec![
                item("新規作成", || Box::new(NewFile), Some("secondary-n")),
                item("開く…", || Box::new(Open), Some("secondary-o")),
                Entry::Separator,
                item("保存", || Box::new(Save), Some("secondary-s")),
                item(
                    "名前を付けて保存…",
                    || Box::new(SaveAs),
                    Some("secondary-shift-s"),
                ),
                Entry::Separator,
                item("終了", || Box::new(Quit), Some("secondary-q")),
            ],
        },
        MenuDef {
            title: "編集",
            entries: vec![
                item("元に戻す", || Box::new(Undo), Some("secondary-z")),
                item("やり直す", || Box::new(Redo), Some("secondary-shift-z")),
                Entry::Separator,
                item("切り取り", || Box::new(Cut), Some("secondary-x")),
                item("コピー", || Box::new(Copy), Some("secondary-c")),
                item("貼り付け", || Box::new(Paste), Some("secondary-v")),
                item("すべて選択", || Box::new(SelectAll), Some("secondary-a")),
                Entry::Separator,
                item("太字", || Box::new(Bold), Some("secondary-b")),
                item("斜体", || Box::new(Italic), Some("secondary-i")),
                item(
                    "インラインコード",
                    || Box::new(InlineCode),
                    Some("secondary-e"),
                ),
                Entry::Separator,
                item(
                    "コマンドパレット…",
                    || Box::new(TogglePalette),
                    Some("secondary-shift-p"),
                ),
            ],
        },
        MenuDef {
            title: "ヘルプ",
            entries: vec![
                item("使い方とキー操作", || Box::new(ShowShortcuts), Some("f1")),
                Entry::Separator,
                item("RabbitDown について", || Box::new(ShowAbout), None),
            ],
        },
    ]
}

/// GPUI 表記のキー（`secondary-shift-s`）を表示用文字列にする。
pub fn shortcut_label(keys: &str) -> String {
    let mac = cfg!(target_os = "macos");
    keys.split(' ')
        .map(|stroke| {
            let parts: Vec<&str> = stroke.split('-').collect();
            let (mods, key) = parts.split_at(parts.len() - 1);
            let mut out: Vec<String> = mods
                .iter()
                .map(|m| {
                    match (*m, mac) {
                        ("secondary", true) | ("cmd", _) => "⌘",
                        ("secondary", false) | ("ctrl", false) => "Ctrl",
                        ("ctrl", true) => "⌃",
                        ("shift", true) => "⇧",
                        ("shift", false) => "Shift",
                        ("alt", true) => "⌥",
                        ("alt", false) => "Alt",
                        (other, _) => other,
                    }
                    .to_string()
                })
                .collect();
            let key = key[0];
            let key = match key {
                "enter" => "Enter".to_string(),
                "escape" => "Esc".to_string(),
                "backspace" => "Backspace".to_string(),
                "tab" => "Tab".to_string(),
                "up" => "↑".to_string(),
                "down" => "↓".to_string(),
                "left" => "←".to_string(),
                "right" => "→".to_string(),
                "home" => "Home".to_string(),
                "end" => "End".to_string(),
                "pageup" => "PageUp".to_string(),
                "pagedown" => "PageDown".to_string(),
                k if k.len() == 1 => k.to_uppercase(),
                k => k.to_uppercase(),
            };
            out.push(key);
            if mac { out.concat() } else { out.join("+") }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 「使い方とキー操作」に載せる、メニュー以外の操作。
pub fn extra_shortcuts() -> Vec<(String, &'static str)> {
    let mac = cfg!(target_os = "macos");
    let k = shortcut_label;
    vec![
        (
            k("enter"),
            "改行（リスト・番号・引用・タスクは自動で継続、空の項目で終了）",
        ),
        (
            format!("{} / {}", k("tab"), k("shift-tab")),
            "リストの字下げ / 字下げを戻す",
        ),
        (
            if mac {
                k("alt-left") + " / " + &k("alt-right")
            } else {
                k("ctrl-left") + " / " + &k("ctrl-right")
            },
            "単語単位で移動",
        ),
        (
            if mac {
                k("cmd-up") + " / " + &k("cmd-down")
            } else {
                k("ctrl-home") + " / " + &k("ctrl-end")
            },
            "文書の先頭 / 末尾へ",
        ),
        (k("escape"), "パレットやダイアログを閉じる"),
        (
            format!("{}+クリック", if mac { "⌘" } else { "Ctrl" }),
            "リンクを開く（.md はエディタで開く）",
        ),
        ("ダブル / トリプルクリック".into(), "単語 / 行を選択"),
    ]
}

/// macOS のネイティブメニューを作る。
#[cfg(target_os = "macos")]
pub fn native_menus() -> Vec<gpui::Menu> {
    let mut out = vec![gpui::Menu {
        name: "RabbitDown".into(),
        items: vec![
            gpui::MenuItem::action("RabbitDown について", ShowAbout),
            gpui::MenuItem::separator(),
            gpui::MenuItem::action("RabbitDown を終了", Quit),
        ],
    }];
    for m in menus() {
        let items = m
            .entries
            .into_iter()
            .map(|e| match e {
                Entry::Separator => gpui::MenuItem::separator(),
                Entry::Item { label, action, .. } => gpui::MenuItem::Action {
                    name: label.into(),
                    action: action(),
                    os_action: None,
                },
            })
            .collect();
        out.push(gpui::Menu {
            name: m.title.into(),
            items,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::KeyBinding;

    #[test]
    fn every_shortcut_matches_a_key_binding() {
        let bindings = crate::key_bindings();
        for m in menus() {
            for e in m.entries {
                let Entry::Item {
                    label,
                    action,
                    shortcut: Some(keys),
                } = e
                else {
                    continue;
                };
                let expected = KeyBinding::new(keys, NewFile, None);
                let act = action();
                let found = bindings.iter().any(|b| {
                    b.keystrokes() == expected.keystrokes() && b.action().partial_eq(act.as_ref())
                });
                assert!(
                    found,
                    "メニュー「{label}」のショートカット {keys} が割り当てられていない"
                );
            }
        }
    }

    #[test]
    fn labels() {
        if cfg!(target_os = "macos") {
            assert_eq!(shortcut_label("secondary-shift-s"), "⌘⇧S");
        } else {
            assert_eq!(shortcut_label("secondary-shift-s"), "Ctrl+Shift+S");
            assert_eq!(shortcut_label("f1"), "F1");
            assert_eq!(shortcut_label("ctrl-home"), "Ctrl+Home");
        }
    }
}
