//! 构建前置检查：`ui.rs` 用 `#[folder = "../../desktop/dist/"]` 内嵌 React 控制台，
//! rust-embed 在目录缺失时会直接编译失败。这里在编译前保证目录存在（CI 里 `npm run build`
//! 先跑，本地 `cargo test` 也不会因为缺 dist 而炸）。
use std::path::Path;

fn main() {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop/dist");
    if !dist.is_dir() {
        let _ = std::fs::create_dir_all(dist.join("assets"));
    }
    let index = dist.join("index.html");
    if !index.is_file() {
        let _ = std::fs::write(
            &index,
            "<!DOCTYPE html><meta charset=\"utf-8\"><title>Relay Gateway</title>\
             <p>控制台尚未构建：请先执行 <code>cd desktop &amp;&amp; npm run build</code>。</p>",
        );
    }
    println!("cargo:rerun-if-changed=../../desktop/dist");
}
