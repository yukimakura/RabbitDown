//! Windows 向けに実行ファイルへアイコンを埋め込む。他の OS では何もしない。

fn main() {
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
