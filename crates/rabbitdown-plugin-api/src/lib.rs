//! RabbitDown プラグインAPI（叩き台）。
//!
//! 方針:
//! - API は GPUI に依存させない。プラグインは `rabbitdown-core` のデータと
//!   プレーンな値だけをやり取りする（UI 実装を差し替えても壊れない）。
//! - 現段階はネイティブ Rust トレイト（ビルトインプラグイン用）。
//!   サードパーティ向けには将来 WASM（wasmtime + Component Model / WIT）で
//!   同じ形のインターフェースを公開する想定。そのため引数・戻り値は
//!   シリアライズ可能な単純型に寄せ、ホストへの参照を持ち回らない。
//! - 速度最優先のため、フックはホットパス（キー入力毎）に置かない。
//!   コマンド実行・保存前後・特定言語のコードブロック描画などに限定する。

use rabbitdown_core::Document;

/// プラグインのメタデータ。
#[derive(Debug, Clone)]
pub struct Manifest {
    /// 逆ドメイン形式などの一意なID（例: `"rabbitdown.word-count"`）
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
}

/// プラグインが提供するコマンド（コマンドパレットに並ぶ）。
#[derive(Debug, Clone)]
pub struct CommandSpec {
    /// プラグイン内で一意なID
    pub id: &'static str,
    /// 表示名（`commands` に渡された言語で）
    pub title: String,
}

/// コマンド実行時にプラグインへ渡す読み取り専用コンテキスト。
pub struct CommandContext<'a> {
    pub document: &'a Document,
    /// 選択範囲（バイトオフセット）
    pub selection: std::ops::Range<usize>,
    /// UI の言語コード（`"en"`、`"ja"` など）。通知メッセージの言語に使う
    pub locale: &'a str,
}

/// プラグインがホストに要求する操作。ホストが検証してから適用する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// テキスト置換（バイトオフセット）
    Replace {
        range: std::ops::Range<usize>,
        text: String,
    },
    /// ステータスバー等への通知
    Notify(String),
}

/// 特定言語のフェンスドコードブロックを置き換えて描画するための結果。
/// （例: mermaid → SVG）。UI 非依存にするため描画済みデータで返す。
#[derive(Debug, Clone)]
pub enum BlockRender {
    Svg(String),
    Text(String),
}

/// プラグイン本体。必要なメソッドだけ実装すればよい。
pub trait Plugin: Send + Sync {
    fn manifest(&self) -> Manifest;

    /// 提供するコマンド。`locale` は UI の言語コード（`"en"`、`"ja"` など）で、
    /// 対応していない言語なら英語で返すとよい。
    fn commands(&self, _locale: &str) -> Vec<CommandSpec> {
        Vec::new()
    }

    fn run_command(&self, _command_id: &str, _cx: &CommandContext) -> Vec<Effect> {
        Vec::new()
    }

    /// このプラグインが描画を担当するコードブロック言語（例: `["mermaid"]`）。
    fn code_block_languages(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn render_code_block(&self, _lang: &str, _source: &str) -> Option<BlockRender> {
        None
    }

    /// 保存直前にテキストを整形したい場合（例: 末尾空白除去）。
    fn before_save(&self, _document: &Document) -> Vec<Effect> {
        Vec::new()
    }
}

/// 登録済みプラグインの集合。
#[derive(Default)]
pub struct Registry {
    plugins: Vec<Box<dyn Plugin>>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 同じIDのプラグインが既にあれば登録を拒否する。
    pub fn register(&mut self, plugin: Box<dyn Plugin>) -> Result<(), String> {
        let id = plugin.manifest().id;
        if self.plugins.iter().any(|p| p.manifest().id == id) {
            return Err(format!("plugin `{id}` is already registered"));
        }
        self.plugins.push(plugin);
        Ok(())
    }

    pub fn plugins(&self) -> impl Iterator<Item = &dyn Plugin> {
        self.plugins.iter().map(|p| p.as_ref())
    }

    /// `"<plugin-id>/<command-id>"` 形式でコマンドを実行する。
    pub fn run_command(&self, qualified_id: &str, cx: &CommandContext) -> Option<Vec<Effect>> {
        let (plugin_id, command_id) = qualified_id.split_once('/')?;
        let plugin = self.plugins().find(|p| p.manifest().id == plugin_id)?;
        Some(plugin.run_command(command_id, cx))
    }

    /// 言語に対応するコードブロック描画プラグインを探す。
    pub fn code_block_renderer(&self, lang: &str) -> Option<&dyn Plugin> {
        self.plugins()
            .find(|p| p.code_block_languages().contains(&lang))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct WordCount;

    impl Plugin for WordCount {
        fn manifest(&self) -> Manifest {
            Manifest {
                id: "rabbitdown.word-count",
                name: "Word Count",
                version: "0.1.0",
            }
        }
        fn commands(&self, _locale: &str) -> Vec<CommandSpec> {
            vec![CommandSpec {
                id: "count",
                title: "文字数を数える".into(),
            }]
        }
        fn run_command(&self, _: &str, cx: &CommandContext) -> Vec<Effect> {
            let n = cx.document.text().len_chars();
            vec![Effect::Notify(format!("{n} 文字"))]
        }
    }

    #[test]
    fn registers_and_runs_command() {
        let mut reg = Registry::new();
        reg.register(Box::new(WordCount)).unwrap();
        assert!(reg.register(Box::new(WordCount)).is_err());

        let doc = Document::from_str("こんにちは");
        let cx = CommandContext {
            document: &doc,
            selection: 0..0,
            locale: "ja",
        };
        let effects = reg.run_command("rabbitdown.word-count/count", &cx).unwrap();
        assert_eq!(effects, vec![Effect::Notify("5 文字".into())]);
        assert!(reg.run_command("nope/count", &cx).is_none());
    }
}
