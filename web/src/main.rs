//! ブラウザー版のページを組み立てる。
//!
//! 計算部分を wasm にビルドし、画面と合わせて 1 つの HTML ファイルにする。wasm も HTML に
//! 埋め込むので、サーバーを立てなくても、ファイルを直接開けば動く。

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use surfit::viz::html;

const APP: &str = include_str!("../app.html");
const PLACEHOLDER: &str = "/*WASM*/";
const TARGET: &str = "wasm32-unknown-unknown";

fn main() -> ExitCode {
    let out = std::env::args_os().nth(1);
    match build(&out.map_or_else(|| PathBuf::from("out/web"), PathBuf::from)) {
        Ok(page) => {
            println!("{} をブラウザーで開いてください", page.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("エラー: {error}");
            ExitCode::FAILURE
        }
    }
}

fn build(out: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let wasm = compile()?;
    let app = APP.replacen(PLACEHOLDER, &STANDARD.encode(wasm), 1);
    std::fs::create_dir_all(out)?;
    let page = out.join("index.html");
    std::fs::write(&page, html::render_extended(&app)?)?;
    Ok(page)
}

fn compile() -> Result<Vec<u8>, Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("ワークスペースの中にある");
    let target = root.join("target");
    // panic の発生箇所としてソースの絶対パスが wasm に残る。配布するファイルにビルドした人の
    // ディレクトリ名が入らないよう、置き換えておく。
    let home = std::env::home_dir().filter(|path| !path.as_os_str().is_empty());
    let mut flags = OsString::new();
    for (path, name) in [(home.as_deref(), "home"), (Some(root), "surfit")] {
        let Some(path) = path else { continue };
        if !flags.is_empty() {
            flags.push("\u{1f}");
        }
        flags.push("--remap-path-prefix=");
        flags.push(path);
        flags.push(format!("=/{name}"));
    }
    let status = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["build", "--package", "surfit-web", "--lib"])
        .args(["--profile", "web", "--target", TARGET, "--target-dir"])
        .arg(&target)
        .env("CARGO_ENCODED_RUSTFLAGS", flags)
        .status()?;
    if !status.success() {
        return Err(format!(
            "wasm をビルドできません。ターゲットがなければ `rustup target add {TARGET}` で追加してください"
        )
        .into());
    }
    let wasm = std::fs::read(target.join(TARGET).join("web/surfit_wasm.wasm"))?;
    for path in [home.as_deref(), Some(root)].into_iter().flatten() {
        let path = path.as_os_str().as_encoded_bytes();
        if wasm.windows(path.len()).any(|window| window == path) {
            return Err("wasm に手元のディレクトリ名が残っています".into());
        }
    }
    Ok(wasm)
}
