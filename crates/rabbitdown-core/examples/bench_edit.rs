//! 大きな文書での1文字入力あたりの処理時間を測る。
//!
//! 使い方: cargo run --release -p rabbitdown-core --example bench_edit -- big.md

use std::time::Instant;

use rabbitdown_core::EditorState;
use rabbitdown_core::markdown::{Analyzer, analyze};

fn main() {
    let path = std::env::args().nth(1).expect("path");
    let src = std::fs::read_to_string(&path).expect("read");
    println!("{} bytes, {} lines", src.len(), src.lines().count());

    let t = Instant::now();
    let full = analyze(&src);
    println!("full analyze: {:?} ({} lines)", t.elapsed(), full.len());

    let mut analyzer = Analyzer::new();
    let t = Instant::now();
    analyzer.analyze(&src);
    println!("chunked analyze (cold): {:?}", t.elapsed());

    let mut ed = EditorState::new(&src);
    ed.set_cursor(src.len() / 2, false);
    let n = 100;
    let mut total_edit = std::time::Duration::ZERO;
    let mut total_text = std::time::Duration::ZERO;
    let mut total_analyze = std::time::Duration::ZERO;
    for _ in 0..n {
        let t = Instant::now();
        ed.insert("あ");
        total_edit += t.elapsed();
        let t = Instant::now();
        let s = ed.text();
        total_text += t.elapsed();
        let t = Instant::now();
        drop(analyzer.analyze(&s));
        total_analyze += t.elapsed();
    }
    println!(
        "per keystroke: edit {:?}, rope->string {:?}, chunked analyze {:?}",
        total_edit / n,
        total_text / n,
        total_analyze / n
    );
}
