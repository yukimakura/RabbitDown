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

    fn commands(&self, locale: &str) -> Vec<CommandSpec> {
        let title = match locale {
            "ja" => "文字数を数える",
            _ => "Count characters",
        };
        vec![CommandSpec {
            id: "count",
            title: title.into(),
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
        let lines = target.len_lines();
        let msg = match cx.locale {
            "ja" => format!("{chars}文字（空白除く）・{lines}行"),
            _ => format!("{chars} characters (excluding spaces), {lines} lines"),
        };
        vec![Effect::Notify(msg)]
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
            locale: "ja",
        };
        assert_eq!(
            WordCount.run_command("count", &cx),
            vec![Effect::Notify("5文字（空白除く）・2行".into())]
        );
        let cx = CommandContext {
            document: &doc,
            selection: 0..6,
            locale: "ja",
        };
        assert_eq!(
            WordCount.run_command("count", &cx),
            vec![Effect::Notify("2文字（空白除く）・1行".into())]
        );
        // 英語
        let cx = CommandContext {
            document: &doc,
            selection: 0..0,
            locale: "en",
        };
        assert_eq!(
            WordCount.run_command("count", &cx),
            vec![Effect::Notify(
                "5 characters (excluding spaces), 2 lines".into()
            )]
        );
        assert_eq!(WordCount.commands("en")[0].title, "Count characters");
        assert_eq!(WordCount.commands("ja")[0].title, "文字数を数える");
    }
}
