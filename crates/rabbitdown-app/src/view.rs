//! エディタビュー（状態・操作・IME・ファイル入出力）。

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Entity, EntityInputHandler, FocusHandle,
    Focusable, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathPromptOptions,
    Pixels, Point, PromptLevel, ScrollWheelEvent, UTF16Selection, Window, actions, div, prelude::*,
    px,
};
use rabbitdown_core::file::{self, LineEnding};
use rabbitdown_core::markdown::{self, LineInfo};
use rabbitdown_core::{EditorState, Motion, Selection, text};
use rabbitdown_plugin_api::{CommandContext, Effect, Registry};

use crate::element::{EditorElement, Frame, HeightIndex};
use crate::i18n::{Lang, T};
use crate::links;
use crate::palette::{Command, CommandKind, Palette};
use crate::theme::Theme;

actions!(
    rabbitdown,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Left,
        Right,
        Up,
        Down,
        WordLeft,
        WordRight,
        LineStart,
        LineEnd,
        DocStart,
        DocEnd,
        PageUp,
        PageDown,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectLineStart,
        SelectLineEnd,
        SelectDocStart,
        SelectDocEnd,
        SelectAll,
        Newline,
        Indent,
        Outdent,
        Undo,
        Redo,
        Copy,
        Cut,
        Paste,
        Bold,
        Italic,
        InlineCode,
        Save,
        SaveAs,
        Open,
        Quit,
        TogglePalette,
        Cancel,
        NewFile,
        ShowShortcuts,
        ShowAbout,
        SetLanguageEn,
        SetLanguageJa,
    ]
);

/// 画面中央に出すダイアログ。
pub(crate) enum Modal {
    About,
    Shortcuts,
    /// 保存先のパス入力（OS の保存ダイアログが使えない場合の代替）
    SavePath {
        input: String,
        error: Option<String>,
    },
}

pub struct EditorView {
    pub(crate) state: EditorState,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) theme: Rc<Theme>,

    /// 行解析結果とソースのスナップショット（state.version と一致するときのみ有効）
    infos: Rc<Vec<LineInfo>>,
    src: Rc<String>,
    infos_version: Option<u64>,
    analyzer: markdown::Analyzer,

    pub(crate) scroll_top: Pixels,
    /// 次のレイアウトでカーソルが見えるようにスクロールする
    pub(crate) autoscroll: bool,
    /// 行の高さの索引
    pub(crate) heights: HeightIndex,
    /// 表の列幅キャッシュ（表の内容のハッシュ → 列幅）
    pub(crate) table_widths: std::collections::HashMap<u64, Vec<Pixels>>,
    /// 直近のレイアウト結果（マウス・IME の座標計算に使う）
    pub(crate) frame: Option<Rc<Frame>>,

    /// 上下移動の目標x（連続した上下移動で列を保つ）
    goal_x: Option<Pixels>,
    is_selecting: bool,

    pub(crate) path: Option<PathBuf>,
    line_ending: LineEnding,
    bom: bool,
    status: Option<String>,
    last_title: String,
    plugins: Rc<Registry>,
    /// 未保存確認の後で閉じる場合に true（閉じる確認を再度出さない）
    pub(crate) closing_confirmed: bool,
    /// コマンドパレット（開いているとき Some）
    pub(crate) palette: Option<Palette>,
    /// ダイアログ（開いているとき Some）
    pub(crate) modal: Option<Modal>,
    /// 開いているメニュー（メニューバーの位置）
    pub(crate) open_menu: Option<usize>,
    /// 表示言語（グローバルの `Lang` に追従する）
    pub(crate) lang: Lang,
}

impl EditorView {
    pub fn new(plugins: Rc<Registry>, cx: &mut Context<Self>) -> Self {
        // 言語が切り替わったら表示し直す
        cx.observe_global::<Lang>(|this, cx| {
            this.lang = *cx.global::<Lang>();
            this.last_title.clear();
            cx.notify();
        })
        .detach();
        Self {
            state: EditorState::new(""),
            focus_handle: cx.focus_handle(),
            theme: Rc::new(Theme::light(
                cx.try_global::<crate::fonts::AppFonts>()
                    .copied()
                    .unwrap_or_else(|| crate::fonts::choose(&[])),
            )),
            infos: Rc::new(Vec::new()),
            src: Rc::new(String::new()),
            infos_version: None,
            analyzer: markdown::Analyzer::new(),
            scroll_top: px(0.),
            autoscroll: false,
            heights: HeightIndex::default(),
            table_widths: Default::default(),
            frame: None,
            goal_x: None,
            is_selecting: false,
            path: None,
            line_ending: LineEnding::Lf,
            bom: false,
            status: None,
            last_title: String::new(),
            plugins,
            closing_confirmed: false,
            palette: None,
            modal: None,
            open_menu: None,
            lang: cx.try_global::<Lang>().copied().unwrap_or(Lang::En),
        }
    }

    /// 起動時の引数で指定されたパスを開く。存在しなければ新規ファイルとして扱う。
    pub fn open_initial(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if path.exists() {
            self.load(path, cx);
        } else {
            self.path = Some(path);
            cx.notify();
        }
    }

    /// 計測用: `RABBITDOWN_BENCH_TYPING=1` のとき、一定間隔で文字を自動入力する。
    pub fn start_typing_bench(&mut self, cx: &mut Context<Self>) {
        if std::env::var_os("RABBITDOWN_BENCH_TYPING").is_none() {
            return;
        }
        let mid = self.state.len() / 2;
        self.state.set_cursor(mid, false);
        cx.spawn(async move |this, cx| {
            for _ in 0..200 {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(30))
                    .await;
                let ok = this
                    .update(cx, |this, cx| {
                        let t = std::time::Instant::now();
                        this.state.insert("あ");
                        log::debug!("bench: insert {:?}", t.elapsed());
                        this.changed(cx);
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        })
        .detach();
    }

    #[cfg(test)]
    pub(crate) fn status_text(&self) -> Option<String> {
        self.status.clone()
    }

    pub fn is_dirty(&self) -> bool {
        self.state.is_dirty()
    }

    /// 解析器（行の変化の取得用）
    pub(crate) fn analyzer(&self) -> &markdown::Analyzer {
        &self.analyzer
    }

    /// 現在のソースと行解析結果（変更があれば再解析）。
    pub(crate) fn snapshot(&mut self) -> (Rc<String>, Rc<Vec<LineInfo>>) {
        if self.infos_version != Some(self.state.version()) {
            let src = self.state.text();
            // 前回の結果を手放してから解析すると、解析器側で複製せずに更新できる
            self.infos = Rc::new(Vec::new());
            self.infos = self.analyzer.analyze(&src);
            self.src = Rc::new(src);
            self.infos_version = Some(self.state.version());
        }
        (self.src.clone(), self.infos.clone())
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.autoscroll = true;
        self.status = None;
        cx.notify();
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.changed(cx);
    }

    fn motion(&mut self, m: Motion, extend: bool, cx: &mut Context<Self>) {
        self.state.move_cursor(m, extend);
        self.moved(cx);
    }

    // ---- アクション ----

    fn backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(Modal::SavePath { input, error }) = self.modal.as_mut() {
            input.pop();
            *error = None;
            return cx.notify();
        }
        if self.modal.is_some() {
            return;
        }
        if let Some(p) = self.palette.as_mut() {
            p.backspace();
            return cx.notify();
        }
        self.state.backspace();
        self.moved(cx);
    }
    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        self.state.delete_forward();
        self.moved(cx);
    }
    fn delete_word_left(&mut self, _: &DeleteWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        // パス入力中は1階層（最後の / まで）消す
        if let Some(Modal::SavePath { input, error }) = self.modal.as_mut() {
            let trimmed = input.strip_suffix('/').unwrap_or(input);
            let cut = trimmed.rfind('/').map(|i| i + 1).unwrap_or(0);
            input.truncate(cut);
            *error = None;
            return cx.notify();
        }
        if let Some(p) = self.palette.as_mut() {
            p.query.clear();
            p.selected = 0;
            return cx.notify();
        }
        self.state.delete_word_back();
        self.moved(cx);
    }
    fn delete_word_right(&mut self, _: &DeleteWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.state.delete_word_forward();
        self.moved(cx);
    }
    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::Left, false, cx)
    }
    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::Right, false, cx)
    }
    fn word_left(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::WordLeft, false, cx)
    }
    fn word_right(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::WordRight, false, cx)
    }
    fn line_start(&mut self, _: &LineStart, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::LineStart, false, cx)
    }
    fn line_end(&mut self, _: &LineEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::LineEnd, false, cx)
    }
    fn doc_start(&mut self, _: &DocStart, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::DocStart, false, cx)
    }
    fn doc_end(&mut self, _: &DocEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::DocEnd, false, cx)
    }
    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::Left, true, cx)
    }
    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::Right, true, cx)
    }
    fn select_word_left(&mut self, _: &SelectWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::WordLeft, true, cx)
    }
    fn select_word_right(&mut self, _: &SelectWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::WordRight, true, cx)
    }
    fn select_line_start(&mut self, _: &SelectLineStart, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::LineStart, true, cx)
    }
    fn select_line_end(&mut self, _: &SelectLineEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::LineEnd, true, cx)
    }
    fn select_doc_start(&mut self, _: &SelectDocStart, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::DocStart, true, cx)
    }
    fn select_doc_end(&mut self, _: &SelectDocEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(Motion::DocEnd, true, cx)
    }
    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.state.select_all();
        self.goal_x = None;
        cx.notify();
    }

    fn up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) {
        if self.modal.is_some() {
            return;
        }
        if let Some(p) = self.palette.as_mut() {
            p.move_selection(-1);
            return cx.notify();
        }
        self.vertical(-1, false, cx)
    }
    fn down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) {
        if self.modal.is_some() {
            return;
        }
        if let Some(p) = self.palette.as_mut() {
            p.move_selection(1);
            return cx.notify();
        }
        self.vertical(1, false, cx)
    }

    // ---- コマンドパレット ----

    /// パレットに並べるコマンド（組み込み＋プラグイン）。
    pub(crate) fn commands(&self) -> Vec<Command> {
        let builtin = [
            (T::New, "new"),
            (T::Open, "open"),
            (T::Save, "save"),
            (T::SaveAs, "save_as"),
            (T::Bold, "bold"),
            (T::Italic, "italic"),
            (T::InlineCode, "code"),
            (T::SelectAll, "select_all"),
            (T::Undo, "undo"),
            (T::Redo, "redo"),
            (T::Usage, "usage"),
            (T::About, "about"),
        ];
        let mut v: Vec<Command> = builtin
            .iter()
            .map(|(t, id)| Command {
                title: self.lang.t(*t).trim_end_matches('…').to_string(),
                kind: CommandKind::Builtin(id),
            })
            .collect();
        // 言語の切り替えもパレットから行えるようにする
        for l in Lang::ALL {
            v.push(Command {
                title: format!("{}: {}", self.lang.t(T::Language), l.native_name()),
                kind: CommandKind::Builtin(l.code()),
            });
        }
        for p in self.plugins.plugins() {
            let m = p.manifest();
            for c in p.commands(self.lang.code()) {
                v.push(Command {
                    title: format!("{}: {}", m.name, c.title),
                    kind: CommandKind::Plugin(format!("{}/{}", m.id, c.id)),
                });
            }
        }
        v
    }

    fn toggle_palette(&mut self, _: &TogglePalette, _: &mut Window, cx: &mut Context<Self>) {
        self.palette = match self.palette {
            Some(_) => None,
            None => Some(Palette::new(self.commands())),
        };
        cx.notify();
    }

    fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<Self>) {
        // 手前にあるものから順に閉じる
        if self.open_menu.take().is_some()
            || self.modal.take().is_some()
            || self.palette.take().is_some()
        {
            cx.notify();
        }
    }

    /// パレット・ダイアログ・メニューのいずれかが開いているか。
    pub(crate) fn overlay_open(&self) -> bool {
        self.palette.is_some() || self.modal.is_some()
    }

    pub(crate) fn show_modal(&mut self, modal: Modal, cx: &mut Context<Self>) {
        self.palette = None;
        self.open_menu = None;
        self.modal = Some(modal);
        cx.notify();
    }

    fn show_shortcuts(&mut self, _: &ShowShortcuts, _: &mut Window, cx: &mut Context<Self>) {
        self.show_modal(Modal::Shortcuts, cx);
    }

    fn show_about(&mut self, _: &ShowAbout, _: &mut Window, cx: &mut Context<Self>) {
        self.show_modal(Modal::About, cx);
    }

    /// 表示言語を切り替えて設定に保存する（すべてのウィンドウに反映される）。
    pub(crate) fn set_language(&mut self, lang: Lang, cx: &mut Context<Self>) {
        self.open_menu = None;
        crate::set_language(lang, cx);
    }

    fn set_language_en(&mut self, _: &SetLanguageEn, _: &mut Window, cx: &mut Context<Self>) {
        self.set_language(Lang::En, cx);
    }

    fn set_language_ja(&mut self, _: &SetLanguageJa, _: &mut Window, cx: &mut Context<Self>) {
        self.set_language(Lang::Ja, cx);
    }

    fn new_file(&mut self, _: &NewFile, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.confirm_discard(window, cx, |this, _, cx| {
            this.state.reset("");
            this.path = None;
            this.line_ending = LineEnding::Lf;
            this.bom = false;
            this.scroll_top = px(0.);
            this.heights = HeightIndex::default();
            this.infos_version = None;
            this.status = Some(this.lang.t(T::NewDocument).into());
            cx.notify();
        });
    }

    /// メニュー項目を実行する。
    pub(crate) fn run_menu_item(
        &mut self,
        action: Box<dyn gpui::Action>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_menu = None;
        window.focus(&self.focus_handle);
        window.dispatch_action(action, cx);
        cx.notify();
    }

    /// 保存先パスの既定値（現在のファイル、なければ作業ディレクトリの untitled.md）。
    fn default_save_path(&self) -> PathBuf {
        self.path.clone().unwrap_or_else(|| {
            std::env::current_dir()
                .unwrap_or_default()
                .join("untitled.md")
        })
    }

    /// パス入力ダイアログで確定したときの処理。
    fn confirm_save_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Modal::SavePath { input, .. }) = &self.modal else {
            return;
        };
        match resolve_save_path(input, std::env::current_dir().ok().as_deref()) {
            Err(e) => {
                let msg = e.message(self.lang);
                if let Some(Modal::SavePath { error, .. }) = self.modal.as_mut() {
                    *error = Some(msg);
                }
                cx.notify();
            }
            Ok(path) => {
                self.modal = None;
                let overwrite = path.exists() && Some(&path) != self.path.as_ref();
                if overwrite {
                    let lang = self.lang;
                    let rx = window.prompt(
                        PromptLevel::Warning,
                        lang.t(T::OverwriteTitle),
                        Some(&lang.overwrite_question(&path.display().to_string())),
                        &[lang.t(T::Overwrite), lang.t(T::Cancel)],
                        cx,
                    );
                    cx.spawn_in(window, async move |this, cx| {
                        if let Ok(0) = rx.await {
                            this.update(cx, |this, cx| this.write_to(path, cx)).ok();
                        }
                    })
                    .detach();
                } else {
                    self.write_to(path, cx);
                }
            }
        }
    }

    pub(crate) fn run_command(
        &mut self,
        cmd: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match cmd.kind {
            CommandKind::Plugin(id) => self.run_plugin_command(&id, cx),
            CommandKind::Builtin(id) => match id {
                "open" => self.open(&Open, window, cx),
                "save" => self.save(&Save, window, cx),
                "save_as" => self.save_as(&SaveAs, window, cx),
                "bold" => self.bold(&Bold, window, cx),
                "italic" => self.italic(&Italic, window, cx),
                "code" => self.inline_code(&InlineCode, window, cx),
                "select_all" => self.select_all(&SelectAll, window, cx),
                "undo" => self.undo(&Undo, window, cx),
                "redo" => self.redo(&Redo, window, cx),
                "new" => self.new_file(&NewFile, window, cx),
                "usage" => self.show_modal(Modal::Shortcuts, cx),
                "about" => self.show_modal(Modal::About, cx),
                code if Lang::from_tag(code).is_some() => {
                    self.set_language(Lang::from_tag(code).unwrap(), cx)
                }
                other => log::warn!("unknown builtin command: {other}"),
            },
        }
    }
    fn select_up(&mut self, _: &SelectUp, _: &mut Window, cx: &mut Context<Self>) {
        self.vertical(-1, true, cx)
    }
    fn select_down(&mut self, _: &SelectDown, _: &mut Window, cx: &mut Context<Self>) {
        self.vertical(1, true, cx)
    }

    fn page_up(&mut self, _: &PageUp, _: &mut Window, cx: &mut Context<Self>) {
        self.page(-1, cx)
    }
    fn page_down(&mut self, _: &PageDown, _: &mut Window, cx: &mut Context<Self>) {
        self.page(1, cx)
    }

    /// 表示上の行（折り返し考慮）で上下に移動する。
    fn vertical(&mut self, dir: i32, extend: bool, cx: &mut Context<Self>) {
        let head = self.state.cursor();
        let target = self.frame.as_ref().and_then(|f| {
            let (pos, row_h) = f.caret_position(head)?;
            let x = self.goal_x.unwrap_or(pos.x);
            self.goal_x = Some(x);
            let y = if dir < 0 {
                pos.y - px(1.)
            } else {
                pos.y + row_h + px(1.)
            };
            f.offset_for_point(gpui::point(x, y), true)
        });
        match target {
            Some(off) if off != head => self.state.set_cursor(off, extend),
            _ => {
                let m = if dir < 0 { Motion::Up } else { Motion::Down };
                self.state.move_cursor(m, extend);
            }
        }
        self.changed(cx);
    }

    fn page(&mut self, dir: i32, cx: &mut Context<Self>) {
        let viewport = self
            .frame
            .as_ref()
            .map(|f| f.viewport_height)
            .unwrap_or(px(600.));
        let lines = ((viewport / self.line_height()) as i32 - 2).max(1);
        for _ in 0..lines {
            self.state
                .move_cursor(if dir < 0 { Motion::Up } else { Motion::Down }, false);
        }
        self.scroll_top = (self.scroll_top + viewport * dir as f32).max(px(0.));
        self.moved(cx);
    }

    pub(crate) fn line_height(&self) -> Pixels {
        self.theme.font_size * self.theme.line_height_ratio
    }

    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<Self>) {
        match self.modal {
            Some(Modal::SavePath { .. }) => return self.confirm_save_path(window, cx),
            Some(_) => {
                self.modal = None;
                return cx.notify();
            }
            None => {}
        }
        if let Some(p) = self.palette.take() {
            if let Some(cmd) = p.selected_command() {
                self.run_command(cmd, window, cx);
            }
            return cx.notify();
        }
        self.state.newline();
        self.moved(cx);
    }
    fn indent(&mut self, _: &Indent, _: &mut Window, cx: &mut Context<Self>) {
        self.state.indent();
        self.moved(cx);
    }
    fn outdent(&mut self, _: &Outdent, _: &mut Window, cx: &mut Context<Self>) {
        self.state.outdent();
        self.moved(cx);
    }
    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        self.state.undo();
        self.moved(cx);
    }
    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        self.state.redo();
        self.moved(cx);
    }
    fn bold(&mut self, _: &Bold, _: &mut Window, cx: &mut Context<Self>) {
        self.state.toggle_wrap("**");
        self.moved(cx);
    }
    fn italic(&mut self, _: &Italic, _: &mut Window, cx: &mut Context<Self>) {
        self.state.toggle_wrap("*");
        self.moved(cx);
    }
    fn inline_code(&mut self, _: &InlineCode, _: &mut Window, cx: &mut Context<Self>) {
        self.state.toggle_wrap("`");
        self.moved(cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.state.selection().is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.state.selected_text()));
        }
    }
    fn cut(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        if !self.state.selection().is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.state.selected_text()));
            self.state.insert("");
            self.moved(cx);
        }
    }
    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            // 改行コードは LF に正規化
            let text = text.replace("\r\n", "\n");
            let range = self.state.selection().range();
            self.state.replace_range(range, &text);
            self.moved(cx);
        }
    }

    // ---- ファイル ----

    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.lang.t(T::Untitled).into());
        let dirty = if self.state.is_dirty() { " ●" } else { "" };
        format!("{name}{dirty} — RabbitDown")
    }

    fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        match self.path.clone() {
            Some(path) => self.write_to(path, cx),
            None => self.save_as(&SaveAs, window, cx),
        }
    }

    fn save_as(&mut self, _: &SaveAs, _: &mut Window, cx: &mut Context<Self>) {
        self.open_menu = None;
        let dir = self
            .path
            .as_ref()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        let rx = cx.prompt_for_new_path(&dir, Some("untitled.md"));
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            this.update(cx, |this, cx| match result {
                Ok(Ok(Some(path))) => this.write_to(path, cx),
                Ok(Ok(None)) => {}
                _ => {
                    // OS の保存ダイアログが使えない環境（コンテナ内など）ではパスを入力してもらう
                    let input = this.default_save_path().display().to_string();
                    this.show_modal(Modal::SavePath { input, error: None }, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn write_to(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        // プラグインの保存前フック
        let effects: Vec<Effect> = self
            .plugins
            .plugins()
            .flat_map(|p| p.before_save(self.state.doc()))
            .collect();
        self.apply_effects(effects);

        let bytes = file::encode(&self.state.text(), self.line_ending, self.bom);
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                self.state.mark_saved();
                self.status = Some(self.lang.saved(&path.display().to_string()));
                self.path = Some(path);
            }
            Err(e) => self.status = Some(self.lang.save_failed(&e.to_string())),
        }
        cx.notify();
    }

    /// 未保存の変更があれば確認し、破棄してよければ `then` を実行する。
    pub(crate) fn confirm_discard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if !self.state.is_dirty() {
            return then(self, window, cx);
        }
        let lang = self.lang;
        let rx = window.prompt(
            PromptLevel::Warning,
            lang.t(T::UnsavedTitle),
            Some(lang.t(T::UnsavedDetail)),
            &[lang.t(T::Discard), lang.t(T::Cancel)],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(0) = rx.await {
                this.update_in(cx, |this, window, cx| then(this, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_discard(window, cx, |_, _, cx| {
            let rx = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            });
            cx.spawn(async move |this, cx| {
                let result = rx.await;
                this.update(cx, |this, cx| match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            this.load(path, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        this.status = Some(this.lang.t(T::FileDialogFailed).into());
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        });
    }

    fn quit(&mut self, _: &Quit, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_discard(window, cx, |_, _, cx| cx.quit());
    }

    /// ファイルを読み込む。失敗した場合は現在の文書とパスをそのまま残す
    /// （読めなかったファイルを空の内容で上書きしないため）。
    pub fn load(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let lang = self.lang;
        let result = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                file::decode(&bytes).map_err(|e| match e {
                    file::LoadError::NotUtf8 => lang.t(T::NotUtf8).to_string(),
                })
            });
        match result {
            Ok(loaded) => {
                self.state.reset(&loaded.text);
                self.line_ending = loaded.line_ending;
                self.bom = loaded.bom;
                self.path = Some(path);
                self.scroll_top = px(0.);
                self.heights = HeightIndex::default();
                self.infos_version = None;
                self.status = None;
            }
            Err(e) => self.status = Some(lang.open_failed(&path.display().to_string(), &e)),
        }
        cx.notify();
    }

    /// プラグインの Effect を適用する。
    fn apply_effects(&mut self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Replace { range, text } => {
                    if range.end <= self.state.len() && range.start <= range.end {
                        self.state.replace_range(range, &text);
                    }
                }
                Effect::Notify(msg) => self.status = Some(msg),
            }
        }
    }

    /// プラグインコマンドを実行する（`"<plugin>/<command>"`）。
    pub fn run_plugin_command(&mut self, id: &str, cx: &mut Context<Self>) {
        let effects = {
            let ctx = CommandContext {
                document: self.state.doc(),
                selection: self.state.selection().range(),
                locale: self.lang.code(),
            };
            self.plugins.run_command(id, &ctx)
        };
        if let Some(effects) = effects {
            self.apply_effects(effects);
            cx.notify();
        }
    }

    // ---- マウス ----

    /// `offset` にあるリンクを開く。開いたら true。
    pub(crate) fn open_link_at(
        &mut self,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (_, infos) = self.snapshot();
        let i = infos
            .partition_point(|l| l.range.start <= offset)
            .saturating_sub(1);
        let Some(dest) = infos.get(i).and_then(|l| {
            l.links
                .iter()
                .find(|(r, _)| r.start <= offset && offset < r.end)
                .map(|(_, u)| u.clone())
        }) else {
            return false;
        };
        match links::resolve(self.path.as_deref(), &dest) {
            Some(links::Target::Url(url)) => cx.open_url(&url),
            Some(links::Target::Markdown(path)) => {
                self.confirm_discard(window, cx, move |this, _, cx| this.load(path, cx));
            }
            Some(links::Target::File(path)) => {
                cx.open_url(&format!("file://{}", path.display()));
            }
            None => return false,
        }
        true
    }

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        if self.open_menu.take().is_some() {
            cx.notify();
            return;
        }
        let Some(off) = self
            .frame
            .as_ref()
            .and_then(|f| f.offset_for_point(ev.position, false))
        else {
            return;
        };
        // Ctrl（macOS は Cmd）+クリックでリンクを開く
        if ev.modifiers.secondary() && self.open_link_at(off, window, cx) {
            return;
        }
        match ev.click_count {
            2 => self.state.select_word_at(off),
            n if n >= 3 => self.state.select_line_at(off),
            _ => self.state.set_cursor(off, ev.modifiers.shift),
        }
        self.state.unmark();
        self.is_selecting = true;
        self.goal_x = None;
        cx.notify();
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_selecting {
            return;
        }
        if let Some(off) = self
            .frame
            .as_ref()
            .and_then(|f| f.offset_for_point(ev.position, false))
            && off != self.state.cursor()
        {
            self.state.set_cursor(off, true);
            self.autoscroll = true;
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_scroll(&mut self, ev: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = ev.delta.pixel_delta(self.line_height());
        self.scroll_top = (self.scroll_top - delta.y).max(px(0.));
        self.autoscroll = false;
        cx.notify();
    }

    // ---- UTF-16 変換 ----

    fn to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        let rope = self.state.doc().text();
        text::offset_to_utf16(rope, r.start)..text::offset_to_utf16(rope, r.end)
    }

    fn utf16_to_range(&self, r: &Range<usize>) -> Range<usize> {
        let rope = self.state.doc().text();
        text::utf16_to_offset(rope, r.start)..text::utf16_to_offset(rope, r.end)
    }

    fn cursor_status(&self) -> String {
        let rope = self.state.doc().text();
        let head = self.state.cursor();
        let line = text::line_of(rope, head);
        let col = rope
            .byte_slice(text::line_start(rope, line)..head)
            .len_chars();
        self.lang.cursor_status(line + 1, col + 1, rope.len_chars())
    }
}

/// 保存先パスの入力エラー。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SavePathError {
    EmptyName,
    NoHome,
    NoCwd,
    IsDir,
    FolderNotFound(PathBuf),
    BadPath,
}

impl SavePathError {
    pub(crate) fn message(&self, lang: Lang) -> String {
        match self {
            SavePathError::EmptyName => lang.t(T::ErrEmptyName).into(),
            SavePathError::NoHome => lang.t(T::ErrNoHome).into(),
            SavePathError::NoCwd => lang.t(T::ErrNoCwd).into(),
            SavePathError::IsDir => lang.t(T::ErrIsDir).into(),
            SavePathError::FolderNotFound(d) => lang.folder_not_found(&d.display().to_string()),
            SavePathError::BadPath => lang.t(T::ErrBadPath).into(),
        }
    }
}

/// 入力された保存先パスを解決する。相対パスは `cwd` 基準、`~/` はホームディレクトリ。
pub(crate) fn resolve_save_path(
    input: &str,
    cwd: Option<&std::path::Path>,
) -> Result<PathBuf, SavePathError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(SavePathError::EmptyName);
    }
    let mut path = if let Some(rest) = input.strip_prefix("~/") {
        let home = std::env::var_os("HOME").ok_or(SavePathError::NoHome)?;
        PathBuf::from(home).join(rest)
    } else {
        PathBuf::from(input)
    };
    if path.is_relative() {
        path = cwd.ok_or(SavePathError::NoCwd)?.join(path);
    }
    if input.ends_with('/') || path.is_dir() {
        return Err(SavePathError::IsDir);
    }
    if path.extension().is_none() {
        path.set_extension("md");
    }
    match path.parent() {
        Some(dir) if dir.is_dir() => Ok(path),
        Some(dir) => Err(SavePathError::FolderNotFound(dir.to_path_buf())),
        None => Err(SavePathError::BadPath),
    }
}

impl Focusable for EditorView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for EditorView {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.utf16_to_range(&range_utf16);
        actual_range.replace(self.to_utf16(&range));
        Some(self.state.doc().text().byte_slice(range).to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let sel = self.state.selection();
        Some(UTF16Selection {
            range: self.to_utf16(&sel.range()),
            reversed: sel.reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.state.marked_range().map(|r| self.to_utf16(&r))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.state.unmark();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Modal::SavePath { input, error }) = self.modal.as_mut() {
            if !new_text.contains(['\n', '\r']) {
                input.push_str(new_text);
                *error = None;
            }
            return cx.notify();
        }
        if self.modal.is_some() {
            return;
        }
        if let Some(p) = self.palette.as_mut() {
            if !new_text.contains(['\n', '\r']) {
                p.push_str(new_text);
            }
            return cx.notify();
        }
        // 改行は Newline アクションで扱う（IME から \n が来た場合も同様）
        if new_text == "\n" || new_text == "\r" {
            self.state.newline();
            return self.moved(cx);
        }
        match range_utf16 {
            Some(r) if self.state.marked_range().is_none() => {
                let range = self.utf16_to_range(&r);
                self.state.set_selection(Selection {
                    anchor: range.start,
                    head: range.end,
                });
                self.state.insert(new_text);
            }
            _ => self.state.insert(new_text),
        }
        self.moved(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // パレット入力中の未確定文字列は確定時にまとめて受け取る
        if self.overlay_open() {
            return;
        }
        let range = range_utf16.map(|r| self.utf16_to_range(&r));
        // 選択範囲は new_text 内の UTF-16 オフセット → バイトに変換
        let selected = new_selected_range_utf16.map(|r| {
            let to_byte = |u: usize| {
                let mut units = 0;
                for (i, c) in new_text.char_indices() {
                    if units >= u {
                        return i;
                    }
                    units += c.len_utf16();
                }
                new_text.len()
            };
            to_byte(r.start)..to_byte(r.end)
        });
        self.state.set_marked_text(range, new_text, selected);
        self.changed(cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.utf16_to_range(&range_utf16);
        let frame = self.frame.as_ref()?;
        let (start, row_h) = frame.caret_position(range.start)?;
        let (end, _) = frame.caret_position(range.end).unwrap_or((start, row_h));
        let end_x = if (end.y - start.y).abs() < px(1.) {
            end.x
        } else {
            start.x
        };
        Some(Bounds::from_corners(
            start,
            gpui::point(end_x.max(start.x + px(1.)), start.y + row_h),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let off = self.frame.as_ref()?.offset_for_point(point, false)?;
        Some(text::offset_to_utf16(self.state.doc().text(), off))
    }
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.title();
        if title != self.last_title {
            window.set_window_title(&title);
            self.last_title = title;
        }
        let theme = self.theme.clone();
        let status_left = self.status.clone().unwrap_or_else(|| {
            self.path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| self.lang.t(T::Untitled).into())
        });
        let status_right = self.cursor_status();
        let entity: Entity<Self> = cx.entity();

        let overlay = self.palette.as_ref().map(|p| {
            let items = p.matches();
            let sel = p.selected.min(items.len().saturating_sub(1));
            let (query, query_color) = if p.query.is_empty() {
                (self.lang.t(T::PalettePlaceholder).to_string(), theme.muted)
            } else {
                (p.query.clone(), theme.text)
            };
            div()
                .absolute()
                .top(px(48.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .w(px(520.))
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.rule)
                        .rounded_md()
                        .shadow_lg()
                        .p_2()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .px_2()
                                .py_1()
                                .mb_1()
                                .border_b_1()
                                .border_color(theme.rule)
                                .text_color(query_color)
                                .child(query),
                        )
                        .children(items.iter().take(12).enumerate().map(|(i, c)| {
                            div()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .when(i == sel, |d| d.bg(theme.selection))
                                .child(c.title.clone())
                        }))
                        .when(items.is_empty(), |d| {
                            d.child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .text_color(theme.muted)
                                    .child(self.lang.t(T::PaletteNoMatch)),
                            )
                        }),
                )
        });

        // macOS はネイティブのメニューバーを使う
        let menu_bar =
            (!cfg!(target_os = "macos")).then(|| crate::chrome::menu_bar(self, &theme, cx));
        let modal = crate::chrome::modal(self, &theme, window, cx);

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(theme.body_font)
            .children(menu_bar)
            .child(
                div()
                    .id("editor")
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    // パレットを開いている間はエディタのキー割り当てを止める
                    .key_context(if self.overlay_open() {
                        "Overlay"
                    } else {
                        "Editor"
                    })
                    .track_focus(&self.focus_handle)
                    .cursor(CursorStyle::IBeam)
                    .on_action(cx.listener(Self::backspace))
                    .on_action(cx.listener(Self::delete))
                    .on_action(cx.listener(Self::delete_word_left))
                    .on_action(cx.listener(Self::delete_word_right))
                    .on_action(cx.listener(Self::left))
                    .on_action(cx.listener(Self::right))
                    .on_action(cx.listener(Self::up))
                    .on_action(cx.listener(Self::down))
                    .on_action(cx.listener(Self::word_left))
                    .on_action(cx.listener(Self::word_right))
                    .on_action(cx.listener(Self::line_start))
                    .on_action(cx.listener(Self::line_end))
                    .on_action(cx.listener(Self::doc_start))
                    .on_action(cx.listener(Self::doc_end))
                    .on_action(cx.listener(Self::page_up))
                    .on_action(cx.listener(Self::page_down))
                    .on_action(cx.listener(Self::select_left))
                    .on_action(cx.listener(Self::select_right))
                    .on_action(cx.listener(Self::select_up))
                    .on_action(cx.listener(Self::select_down))
                    .on_action(cx.listener(Self::select_word_left))
                    .on_action(cx.listener(Self::select_word_right))
                    .on_action(cx.listener(Self::select_line_start))
                    .on_action(cx.listener(Self::select_line_end))
                    .on_action(cx.listener(Self::select_doc_start))
                    .on_action(cx.listener(Self::select_doc_end))
                    .on_action(cx.listener(Self::select_all))
                    .on_action(cx.listener(Self::newline))
                    .on_action(cx.listener(Self::indent))
                    .on_action(cx.listener(Self::outdent))
                    .on_action(cx.listener(Self::undo))
                    .on_action(cx.listener(Self::redo))
                    .on_action(cx.listener(Self::copy))
                    .on_action(cx.listener(Self::cut))
                    .on_action(cx.listener(Self::paste))
                    .on_action(cx.listener(Self::bold))
                    .on_action(cx.listener(Self::italic))
                    .on_action(cx.listener(Self::inline_code))
                    .on_action(cx.listener(Self::save))
                    .on_action(cx.listener(Self::save_as))
                    .on_action(cx.listener(Self::open))
                    .on_action(cx.listener(Self::quit))
                    .on_action(cx.listener(Self::toggle_palette))
                    .on_action(cx.listener(Self::cancel))
                    .on_action(cx.listener(Self::new_file))
                    .on_action(cx.listener(Self::show_shortcuts))
                    .on_action(cx.listener(Self::show_about))
                    .on_action(cx.listener(Self::set_language_en))
                    .on_action(cx.listener(Self::set_language_ja))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .on_mouse_move(cx.listener(Self::on_mouse_move))
                    .on_scroll_wheel(cx.listener(Self::on_scroll))
                    .child(EditorElement::new(entity)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .px_4()
                    .py_1()
                    .text_size(px(12.))
                    .bg(theme.status_bg)
                    .text_color(theme.status_text)
                    .child(status_left)
                    .child(status_right),
            )
            .children(overlay)
            .children(modal)
    }
}
