//! 同梱プラグイン。プラグインAPIの利用例も兼ねる。

use rabbitdown_plugin_api::{CommandContext, CommandSpec, Effect, Manifest, Plugin};

pub fn builtin() -> Vec<Box<dyn Plugin>> {
    vec![Box::new(WordCount)]
}

/// 文字数・行数を数える。
pub struct WordCount;

impl Plugin for WordCount {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "rabbitdown.word-count",
            name: "Word Count",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn commands(&self) -> Vec<CommandSpec> {
        vec![CommandSpec {
            id: "count",
            title: "文字数を数える",
        }]
    }

    fn run_command(&self, _command_id: &str, cx: &CommandContext) -> Vec<Effect> {
        let text = cx.document.text();
        let target = if cx.selection.is_empty() {
            text.slice(..)
        } else {
            text.byte_slice(cx.selection.clone())
        };
        let chars = target.chars().filter(|c| !c.is_whitespace()).count();
        vec![Effect::Notify(format!(
            "{chars}文字（空白除く）・{}行",
            target.len_lines()
        ))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rabbitdown_core::Document;

    #[test]
    fn counts_non_whitespace_chars() {
        let doc = Document::from_str("あい う\nab");
        let cx = CommandContext {
            document: &doc,
            selection: 0..0,
        };
        assert_eq!(
            WordCount.run_command("count", &cx),
            vec![Effect::Notify("5文字（空白除く）・2行".into())]
        );
        let cx = CommandContext {
            document: &doc,
            selection: 0..6,
        };
        assert_eq!(
            WordCount.run_command("count", &cx),
            vec![Effect::Notify("2文字（空白除く）・1行".into())]
        );
    }
}
