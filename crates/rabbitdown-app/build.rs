//! ビルド時の処理:
//! - `locales/*.toml`（1 言語 1 ファイル）から UI 文言のコードを生成する。
//!   英語（`en.toml`）を基準に、他の言語のキーの過不足・差し込み部分の食い違いがあればビルドを止める。
//! - Windows 向けに実行ファイルへアイコンを埋め込む。

#[path = "src/locale_format.rs"]
mod locale_format;

use std::fmt::Write as _;
use std::path::Path;

use locale_format::{LocaleFile, camel, check_against, parse};

const REFERENCE: &str = "en";

fn main() {
    generate_locales();
    embed_windows_icon();
}

fn generate_locales() {
    let dir = Path::new("locales");
    println!("cargo:rerun-if-changed=locales");

    let mut locales: Vec<(String, LocaleFile)> = Vec::new();
    for entry in std::fs::read_dir(dir).expect("locales ディレクトリがありません") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let code = path.file_stem().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        let file = parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        locales.push((code, file));
    }
    // 基準の言語を先頭に、残りはコード順
    locales.sort_by(|a, b| (a.0 != REFERENCE, &a.0).cmp(&(b.0 != REFERENCE, &b.0)));
    assert!(
        locales.first().map(|l| l.0.as_str()) == Some(REFERENCE),
        "locales/{REFERENCE}.toml（基準の言語）がありません"
    );

    let reference = &locales[0].1;
    let mut errors = Vec::new();
    for (code, file) in &locales {
        if file.get("_name").is_none() {
            errors.push(format!("{code}: `_name`（言語名）がありません"));
        }
        if code != REFERENCE {
            errors.extend(check_against(
                reference,
                file,
                &format!("locales/{code}.toml"),
            ));
        }
    }
    if !errors.is_empty() {
        panic!("言語ファイルに問題があります:\n  {}", errors.join("\n  "));
    }

    let n = locales.len();
    let variants: Vec<String> = locales.iter().map(|(c, _)| camel(c)).collect();
    let keys: Vec<&str> = reference
        .entries
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| !k.starts_with('_'))
        .collect();

    let mut out = String::new();
    writeln!(
        out,
        "// locales/*.toml から build.rs が生成したコード。直接編集しない。"
    )
    .unwrap();
    writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]").unwrap();
    writeln!(out, "pub enum Lang {{ {} }}", variants.join(", ")).unwrap();
    writeln!(out, "const LANGS: usize = {n};").unwrap();
    writeln!(out, "impl Lang {{").unwrap();
    writeln!(
        out,
        "    pub const ALL: [Lang; LANGS] = [{}];",
        variants
            .iter()
            .map(|v| format!("Lang::{v}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
    .unwrap();
    writeln!(out, "    fn index(self) -> usize {{ self as usize }}").unwrap();
    writeln!(
        out,
        "    /// 設定ファイル等で使う言語コード（ファイル名）\n    pub fn code(self) -> &'static str {{ [{}][self.index()] }}",
        locales.iter().map(|(c, _)| format!("{c:?}")).collect::<Vec<_>>().join(", ")
    )
    .unwrap();
    writeln!(
        out,
        "    /// その言語自身での名前（言語メニューに表示する）\n    pub fn native_name(self) -> &'static str {{ [{}][self.index()] }}",
        locales
            .iter()
            .map(|(_, f)| format!("{:?}", f.get("_name").unwrap()))
            .collect::<Vec<_>>()
            .join(", ")
    )
    .unwrap();
    writeln!(out, "}}").unwrap();

    writeln!(
        out,
        "/// 文言のキー（`locales/en.toml` のキーを CamelCase にしたもの）"
    )
    .unwrap();
    writeln!(out, "#[allow(dead_code)]").unwrap();
    writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]").unwrap();
    writeln!(
        out,
        "pub enum T {{ {} }}",
        keys.iter().map(|k| camel(k)).collect::<Vec<_>>().join(", ")
    )
    .unwrap();
    writeln!(out, "fn texts(key: T) -> [&'static str; LANGS] {{").unwrap();
    writeln!(out, "    match key {{").unwrap();
    for k in &keys {
        let vals: Vec<String> = locales
            .iter()
            .map(|(_, f)| format!("{:?}", f.get(k).unwrap()))
            .collect();
        writeln!(out, "        T::{} => [{}],", camel(k), vals.join(", ")).unwrap();
    }
    writeln!(out, "    }}\n}}").unwrap();

    // 言語ごとの切り替えアクション（メニュー・ネイティブメニュー用）
    let actions: Vec<String> = variants.iter().map(|v| format!("SetLanguage{v}")).collect();
    writeln!(
        out,
        "gpui::actions!(rabbitdown_language, [{}]);",
        actions.join(", ")
    )
    .unwrap();
    writeln!(out, "/// 言語を切り替えるアクションを作る関数").unwrap();
    writeln!(
        out,
        "pub fn set_language_action(lang: Lang) -> fn() -> Box<dyn gpui::Action> {{\n    match lang {{"
    )
    .unwrap();
    for (v, a) in variants.iter().zip(&actions) {
        writeln!(out, "        Lang::{v} => || Box::new({a}),").unwrap();
    }
    writeln!(out, "    }}\n}}").unwrap();
    writeln!(out, "/// 言語切り替えアクションのハンドラを要素に登録する").unwrap();
    writeln!(
        out,
        "pub fn on_language_actions<E: gpui::InteractiveElement>(el: E, cx: &mut gpui::Context<crate::view::EditorView>) -> E {{"
    )
    .unwrap();
    writeln!(out, "    el").unwrap();
    for (v, a) in variants.iter().zip(&actions) {
        writeln!(
            out,
            "        .on_action(cx.listener(|this, _: &{a}, _, cx| this.set_language(Lang::{v}, cx)))"
        )
        .unwrap();
    }
    writeln!(out, "}}").unwrap();

    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("i18n_gen.rs");
    std::fs::write(dest, out).unwrap();
}

fn embed_windows_icon() {
    println!("cargo:rerun-if-changed=../../assets/icons/rabbitdown.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icons/rabbitdown.ico");
        res.set("ProductName", "RabbitDown");
        res.set("FileDescription", "RabbitDown Markdown Editor");
        if let Err(e) = res.compile() {
            println!("cargo:warning=アイコンを埋め込めませんでした: {e}");
        }
    }
}
