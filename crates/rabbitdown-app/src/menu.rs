//! メニューの定義（アプリ内メニューバーと macOS のネイティブメニューで共用）。

use gpui::Action;

use crate::i18n::{Lang, T};
use crate::view::*;

/// メニュー項目。
pub enum Entry {
    Item {
        label: String,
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

fn item(label: &str, action: fn() -> Box<dyn Action>, shortcut: Option<&'static str>) -> Entry {
    Entry::Item {
        label: label.to_string(),
        action,
        shortcut,
    }
}

/// 言語を切り替えるアクション。
pub fn set_language_action(lang: Lang) -> fn() -> Box<dyn Action> {
    match lang {
        Lang::En => || Box::new(SetLanguageEn),
        Lang::Ja => || Box::new(SetLanguageJa),
    }
}

pub fn menus(lang: Lang) -> Vec<MenuDef> {
    let t = |k| lang.t(k);
    let mut help = vec![
        item(t(T::Usage), || Box::new(ShowShortcuts), Some("f1")),
        Entry::Separator,
    ];
    // 言語の一覧（各言語自身の名前で表示し、選択中に ✓ を付ける）
    for l in Lang::ALL {
        let mark = if l == lang { "✓ " } else { "    " };
        help.push(Entry::Item {
            label: format!("{mark}{}", l.native_name()),
            action: set_language_action(l),
            shortcut: None,
        });
    }
    help.push(Entry::Separator);
    help.push(item(t(T::About), || Box::new(ShowAbout), None));

    vec![
        MenuDef {
            title: t(T::MenuFile),
            entries: vec![
                item(t(T::New), || Box::new(NewFile), Some("secondary-n")),
                item(t(T::Open), || Box::new(Open), Some("secondary-o")),
                Entry::Separator,
                item(t(T::Save), || Box::new(Save), Some("secondary-s")),
                item(t(T::SaveAs), || Box::new(SaveAs), Some("secondary-shift-s")),
                Entry::Separator,
                item(t(T::Quit), || Box::new(Quit), Some("secondary-q")),
            ],
        },
        MenuDef {
            title: t(T::MenuEdit),
            entries: vec![
                item(t(T::Undo), || Box::new(Undo), Some("secondary-z")),
                item(t(T::Redo), || Box::new(Redo), Some("secondary-shift-z")),
                Entry::Separator,
                item(t(T::Cut), || Box::new(Cut), Some("secondary-x")),
                item(t(T::Copy), || Box::new(Copy), Some("secondary-c")),
                item(t(T::Paste), || Box::new(Paste), Some("secondary-v")),
                item(t(T::SelectAll), || Box::new(SelectAll), Some("secondary-a")),
                Entry::Separator,
                item(t(T::Bold), || Box::new(Bold), Some("secondary-b")),
                item(t(T::Italic), || Box::new(Italic), Some("secondary-i")),
                item(
                    t(T::InlineCode),
                    || Box::new(InlineCode),
                    Some("secondary-e"),
                ),
                Entry::Separator,
                item(
                    t(T::CommandPalette),
                    || Box::new(TogglePalette),
                    Some("secondary-shift-p"),
                ),
            ],
        },
        MenuDef {
            title: t(T::MenuHelp),
            entries: help,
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
pub fn extra_shortcuts(lang: Lang) -> Vec<(String, &'static str)> {
    let mac = cfg!(target_os = "macos");
    let k = shortcut_label;
    vec![
        (k("enter"), lang.t(T::HelpNewline)),
        (
            format!("{} / {}", k("tab"), k("shift-tab")),
            lang.t(T::HelpIndent),
        ),
        (
            if mac {
                k("alt-left") + " / " + &k("alt-right")
            } else {
                k("ctrl-left") + " / " + &k("ctrl-right")
            },
            lang.t(T::HelpWordMove),
        ),
        (
            if mac {
                k("cmd-up") + " / " + &k("cmd-down")
            } else {
                k("ctrl-home") + " / " + &k("ctrl-end")
            },
            lang.t(T::HelpDocEdges),
        ),
        (k("escape"), lang.t(T::HelpEscape)),
        (
            lang.click_with(if mac { "⌘" } else { "Ctrl" }),
            lang.t(T::HelpLinkClick),
        ),
        (
            lang.t(T::HelpMultiClickKeys).to_string(),
            lang.t(T::HelpMultiClick),
        ),
    ]
}

/// macOS のネイティブメニューを作る。
#[cfg(target_os = "macos")]
pub fn native_menus(lang: Lang) -> Vec<gpui::Menu> {
    let mut out = vec![gpui::Menu {
        name: "RabbitDown".into(),
        items: vec![
            gpui::MenuItem::action(lang.t(T::About), ShowAbout),
            gpui::MenuItem::separator(),
            gpui::MenuItem::action(lang.t(T::QuitApp), Quit),
        ],
    }];
    for m in menus(lang) {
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
        for m in menus(Lang::Ja) {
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
    fn menus_follow_language_and_mark_current() {
        for lang in Lang::ALL {
            let ms = menus(lang);
            assert_eq!(ms[0].title, lang.t(T::MenuFile));
            let help_labels: Vec<String> = ms[2]
                .entries
                .iter()
                .filter_map(|e| match e {
                    Entry::Item { label, .. } => Some(label.clone()),
                    _ => None,
                })
                .collect();
            for l in Lang::ALL {
                let mark = if l == lang { "✓ " } else { "    " };
                assert!(help_labels.contains(&format!("{mark}{}", l.native_name())));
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
