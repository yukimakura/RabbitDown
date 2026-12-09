//! 多言語対応（UI の文言）。
//!
//! 言語を追加するには:
//! 1. [`Lang`] に列挙子を足し、[`Lang::ALL`]・[`Lang::code`]・[`Lang::native_name`]・
//!    [`Lang::index`] を更新する
//! 2. [`texts`] の各配列と、引数付きの文言（`impl Lang` の各メソッド）に訳を足す
//!
//! 各文言は言語数と同じ長さの配列で持つため、訳が欠けているとコンパイルエラーになる。

use gpui::Global;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Ja,
}

impl Global for Lang {}

/// 対応言語の数（[`texts`] の配列の長さ）
const LANGS: usize = 2;

impl Lang {
    pub const ALL: [Lang; LANGS] = [Lang::En, Lang::Ja];

    fn index(self) -> usize {
        match self {
            Lang::En => 0,
            Lang::Ja => 1,
        }
    }

    /// 設定ファイル等で使う言語コード
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ja => "ja",
        }
    }

    /// その言語自身での名前（言語メニューに表示する）
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ja => "日本語",
        }
    }

    /// `ja`、`ja_JP.UTF-8`、`en-US` などの表記から言語を求める。
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let primary = tag
            .split(['_', '-', '.', '@'])
            .next()?
            .trim()
            .to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == primary)
    }

    /// 起動時の言語: 環境変数 `RABBITDOWN_LANG` → 保存済みの設定 → OS の言語 → 英語
    pub fn detect(saved: Option<&str>) -> Lang {
        std::env::var("RABBITDOWN_LANG")
            .ok()
            .and_then(|v| Lang::from_tag(&v))
            .or_else(|| saved.and_then(Lang::from_tag))
            .or_else(|| sys_locale::get_locales().find_map(|l| Lang::from_tag(&l)))
            .unwrap_or(Lang::En)
    }

    pub fn t(self, key: T) -> &'static str {
        texts(key)[self.index()]
    }

    // ---- 引数付きの文言 ----

    pub fn version(self, v: &str) -> String {
        match self {
            Lang::En => format!("Version {v}"),
            Lang::Ja => format!("バージョン {v}"),
        }
    }

    pub fn saved(self, path: &str) -> String {
        match self {
            Lang::En => format!("Saved: {path}"),
            Lang::Ja => format!("保存しました: {path}"),
        }
    }

    pub fn save_failed(self, err: &str) -> String {
        match self {
            Lang::En => format!("Could not save: {err}"),
            Lang::Ja => format!("保存に失敗しました: {err}"),
        }
    }

    pub fn open_failed(self, path: &str, err: &str) -> String {
        match self {
            Lang::En => format!("Could not open {path}: {err}"),
            Lang::Ja => format!("{path} を開けませんでした: {err}"),
        }
    }

    pub fn overwrite_question(self, path: &str) -> String {
        match self {
            Lang::En => format!("Overwrite {path}?"),
            Lang::Ja => format!("{path} を上書きしますか？"),
        }
    }

    pub fn folder_not_found(self, dir: &str) -> String {
        match self {
            Lang::En => format!("Folder not found: {dir}"),
            Lang::Ja => format!("フォルダが見つかりません: {dir}"),
        }
    }

    pub fn cursor_status(self, line: usize, col: usize, chars: usize) -> String {
        match self {
            Lang::En => format!("Ln {line}, Col {col} · {chars} chars"),
            Lang::Ja => format!("{line}行 {col}列 · {chars}文字"),
        }
    }

    pub fn click_with(self, modifier: &str) -> String {
        match self {
            Lang::En => format!("{modifier}+Click"),
            Lang::Ja => format!("{modifier}+クリック"),
        }
    }
}

/// 引数のない文言のキー。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum T {
    // メニュー
    MenuFile,
    MenuEdit,
    MenuHelp,
    New,
    Open,
    Save,
    SaveAs,
    Quit,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    QuitApp,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Bold,
    Italic,
    InlineCode,
    CommandPalette,
    Usage,
    About,
    Language,
    // ダイアログ
    AppDescription,
    AppTech,
    CloseHint,
    SectionEditing,
    SectionDisplay,
    DisplayExplain,
    SaveAsTitle,
    SaveAsPrompt,
    SaveAsHint,
    UnsavedTitle,
    UnsavedDetail,
    Discard,
    Cancel,
    OverwriteTitle,
    Overwrite,
    // パレット・ステータス
    PalettePlaceholder,
    PaletteNoMatch,
    Untitled,
    NewDocument,
    FileDialogFailed,
    NotUtf8,
    // 保存先の入力エラー
    ErrEmptyName,
    ErrNoHome,
    ErrNoCwd,
    ErrIsDir,
    ErrBadPath,
    // 使い方（メニュー以外の操作）
    HelpNewline,
    HelpIndent,
    HelpWordMove,
    HelpDocEdges,
    HelpEscape,
    HelpLinkClick,
    HelpMultiClickKeys,
    HelpMultiClick,
}

/// 各文言の訳（[`Lang::ALL`] の順）。
fn texts(key: T) -> [&'static str; LANGS] {
    use T::*;
    match key {
        MenuFile => ["File", "ファイル"],
        MenuEdit => ["Edit", "編集"],
        MenuHelp => ["Help", "ヘルプ"],
        New => ["New", "新規作成"],
        Open => ["Open…", "開く…"],
        Save => ["Save", "保存"],
        SaveAs => ["Save As…", "名前を付けて保存…"],
        Quit => ["Quit", "終了"],
        QuitApp => ["Quit RabbitDown", "RabbitDown を終了"],
        Undo => ["Undo", "元に戻す"],
        Redo => ["Redo", "やり直す"],
        Cut => ["Cut", "切り取り"],
        Copy => ["Copy", "コピー"],
        Paste => ["Paste", "貼り付け"],
        SelectAll => ["Select All", "すべて選択"],
        Bold => ["Bold", "太字"],
        Italic => ["Italic", "斜体"],
        InlineCode => ["Inline Code", "インラインコード"],
        CommandPalette => ["Command Palette…", "コマンドパレット…"],
        Usage => ["Usage and Shortcuts", "使い方とキー操作"],
        About => ["About RabbitDown", "RabbitDown について"],
        Language => ["Language", "言語"],
        AppDescription => [
            "A fast Markdown editor that formats text as you type.",
            "書いたその場で整形表示される、高速な Markdown エディタ。",
        ],
        AppTech => [
            "Built with Rust + GPUI / Linux, macOS, Windows / License: GPL-3.0",
            "Rust + GPUI 製 / Linux・macOS・Windows 対応 / ライセンス: GPL-3.0",
        ],
        CloseHint => ["Press Esc or Enter to close", "Esc または Enter で閉じる"],
        SectionEditing => ["While editing", "編集中の操作"],
        SectionDisplay => ["About the display", "表示について"],
        DisplayExplain => [
            "Only the line with the cursor shows its Markdown markup; other lines are rendered. Code blocks and tables switch as a whole.",
            "カーソルのある行だけ Markdown 記号が見え、他の行は整形して表示されます。コードブロックと表はブロック全体が切り替わります。",
        ],
        SaveAsTitle => ["Save As", "名前を付けて保存"],
        SaveAsPrompt => [
            "Enter the path to save to (relative paths are based on the working directory; .md is added if there is no extension)",
            "保存先のパスを入力してください（相対パスは作業ディレクトリ基準、拡張子省略時は .md）",
        ],
        SaveAsHint => [
            "Enter to save / Esc to cancel",
            "Enter で保存 / Esc でキャンセル",
        ],
        UnsavedTitle => ["You have unsaved changes", "変更が保存されていません"],
        UnsavedDetail => [
            "If you continue without saving, your changes will be lost.",
            "保存せずに続けると、変更は失われます。",
        ],
        Discard => ["Discard and Continue", "破棄して続ける"],
        Cancel => ["Cancel", "キャンセル"],
        OverwriteTitle => [
            "A file with that name already exists",
            "同じ名前のファイルがあります",
        ],
        Overwrite => ["Overwrite", "上書き"],
        PalettePlaceholder => ["Type a command…", "コマンドを入力…"],
        PaletteNoMatch => ["No matching commands", "一致するコマンドはありません"],
        Untitled => ["Untitled", "無題"],
        NewDocument => ["Created a new document", "新しい文書を作成しました"],
        FileDialogFailed => [
            "Could not open the file dialog",
            "ファイルダイアログを開けませんでした",
        ],
        NotUtf8 => ["The file is not valid UTF-8", "UTF-8 として読み込めません"],
        ErrEmptyName => ["Enter a file name", "ファイル名を入力してください"],
        ErrNoHome => [
            "Could not find the home directory",
            "ホームディレクトリが分かりません",
        ],
        ErrNoCwd => [
            "Could not find the working directory",
            "作業ディレクトリが分かりません",
        ],
        ErrIsDir => [
            "Specify a file name, not a folder",
            "フォルダではなくファイル名を指定してください",
        ],
        ErrBadPath => ["Invalid save location", "保存先が正しくありません"],
        HelpNewline => [
            "New line (continues lists, numbering, quotes, and tasks; ends on an empty item)",
            "改行（リスト・番号・引用・タスクは自動で継続、空の項目で終了）",
        ],
        HelpIndent => [
            "Indent / outdent list items",
            "リストの字下げ / 字下げを戻す",
        ],
        HelpWordMove => ["Move by word", "単語単位で移動"],
        HelpDocEdges => ["Go to start / end of document", "文書の先頭 / 末尾へ"],
        HelpEscape => [
            "Close the palette or dialog",
            "パレットやダイアログを閉じる",
        ],
        HelpLinkClick => [
            "Open a link (.md files open in the editor)",
            "リンクを開く（.md はエディタで開く）",
        ],
        HelpMultiClickKeys => ["Double / triple click", "ダブル / トリプルクリック"],
        HelpMultiClick => ["Select word / line", "単語 / 行を選択"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags() {
        assert_eq!(Lang::from_tag("ja_JP.UTF-8"), Some(Lang::Ja));
        assert_eq!(Lang::from_tag("ja-JP"), Some(Lang::Ja));
        assert_eq!(Lang::from_tag("JA"), Some(Lang::Ja));
        assert_eq!(Lang::from_tag("en-US"), Some(Lang::En));
        assert_eq!(Lang::from_tag("C"), None);
        assert_eq!(Lang::from_tag("fr_FR"), None);
        assert_eq!(Lang::from_tag(""), None);
    }

    #[test]
    fn saved_setting_is_used_when_no_env() {
        // 環境変数が設定されている CI でも通るよう、設定値が有効な場合だけ確認する
        if std::env::var("RABBITDOWN_LANG").is_err() {
            assert_eq!(Lang::detect(Some("ja")), Lang::Ja);
            assert_eq!(Lang::detect(Some("en")), Lang::En);
        }
    }

    #[test]
    fn codes_round_trip() {
        for l in Lang::ALL {
            assert_eq!(Lang::from_tag(l.code()), Some(l));
            assert_eq!(Lang::ALL[l.index()], l);
        }
    }

    #[test]
    fn translations_are_not_empty() {
        // 代表的なキーで、すべての言語の訳が空でないこと
        for key in [
            T::MenuFile,
            T::Untitled,
            T::DisplayExplain,
            T::HelpMultiClick,
        ] {
            for l in Lang::ALL {
                assert!(!l.t(key).is_empty(), "{key:?} / {l:?}");
            }
        }
    }
}
