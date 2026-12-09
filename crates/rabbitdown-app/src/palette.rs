//! コマンドパレットの状態と絞り込み（GPUI 非依存）。

/// パレットに並ぶコマンド。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandKind {
    /// アプリ組み込みのアクション（`view.rs` で実行する）
    Builtin(&'static str),
    /// プラグインのコマンド（`"<plugin>/<command>"`）
    Plugin(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub title: String,
    pub kind: CommandKind,
}

/// 文字が順番に含まれていれば一致（大文字小文字は区別しない）。
/// 戻り値はスコア（小さいほど良い）: 連続一致・先頭一致を優先する。
pub fn fuzzy_score(query: &str, title: &str) -> Option<usize> {
    if query.is_empty() {
        return Some(0);
    }
    let title_l: Vec<char> = title.to_lowercase().chars().collect();
    let query_l: Vec<char> = query.to_lowercase().chars().collect();
    // 部分文字列一致は最優先
    let t: String = title_l.iter().collect();
    let q: String = query_l.iter().collect();
    if let Some(pos) = t.find(&q) {
        return Some(t[..pos].chars().count());
    }
    let mut score = 100;
    let mut ti = 0;
    let mut last = None;
    for qc in &query_l {
        let found = title_l[ti..].iter().position(|c| c == qc)?;
        let idx = ti + found;
        if let Some(l) = last {
            score += idx - l - 1;
        } else {
            score += idx;
        }
        last = Some(idx);
        ti = idx + 1;
    }
    Some(score)
}

#[derive(Debug, Clone, Default)]
pub struct Palette {
    pub query: String,
    pub selected: usize,
    commands: Vec<Command>,
}

impl Palette {
    pub fn new(commands: Vec<Command>) -> Self {
        Self {
            query: String::new(),
            selected: 0,
            commands,
        }
    }

    /// 絞り込み結果（スコア順、同点は元の順）。
    pub fn matches(&self) -> Vec<&Command> {
        let mut v: Vec<(usize, usize, &Command)> = self
            .commands
            .iter()
            .enumerate()
            .filter_map(|(i, c)| fuzzy_score(&self.query, &c.title).map(|s| (s, i, c)))
            .collect();
        v.sort_by_key(|(s, i, _)| (*s, *i));
        v.into_iter().map(|(_, _, c)| c).collect()
    }

    pub fn push_str(&mut self, s: &str) {
        self.query.push_str(s);
        self.selected = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    pub fn move_selection(&mut self, delta: i32) {
        let n = self.matches().len();
        if n == 0 {
            self.selected = 0;
            return;
        }
        let cur = self.selected.min(n - 1) as i32;
        self.selected = (cur + delta).rem_euclid(n as i32) as usize;
    }

    pub fn selected_command(&self) -> Option<Command> {
        self.matches().get(self.selected).map(|c| (*c).clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(t: &str) -> Command {
        Command {
            title: t.into(),
            kind: CommandKind::Builtin("x"),
        }
    }

    #[test]
    fn fuzzy() {
        assert_eq!(fuzzy_score("", "保存"), Some(0));
        assert_eq!(fuzzy_score("保存", "名前を付けて保存"), Some(6));
        assert_eq!(fuzzy_score("save", "File: Save"), Some(6));
        assert!(fuzzy_score("fs", "File: Save").is_some());
        assert_eq!(fuzzy_score("zz", "File: Save"), None);
        // 部分文字列一致はあいまい一致より優先
        assert!(fuzzy_score("save", "Save") < fuzzy_score("sv", "Save"));
    }

    #[test]
    fn filtering_and_selection() {
        let mut p = Palette::new(vec![
            cmd("ファイルを開く"),
            cmd("保存"),
            cmd("名前を付けて保存"),
        ]);
        assert_eq!(p.matches().len(), 3);
        p.push_str("保存");
        let titles: Vec<_> = p.matches().iter().map(|c| c.title.clone()).collect();
        assert_eq!(titles, vec!["保存", "名前を付けて保存"]);
        p.move_selection(1);
        assert_eq!(p.selected_command().unwrap().title, "名前を付けて保存");
        p.move_selection(1);
        assert_eq!(p.selected_command().unwrap().title, "保存");
        p.move_selection(-1);
        assert_eq!(p.selected_command().unwrap().title, "名前を付けて保存");
        p.backspace();
        p.backspace();
        assert_eq!(p.selected, 0);
        assert_eq!(p.matches().len(), 3);
        p.push_str("zzz");
        p.move_selection(1);
        assert_eq!(p.selected_command(), None);
    }
}
