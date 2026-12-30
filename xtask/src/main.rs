// Copyright 2026 agwlvssainokuni
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! 開発用の道具。
//!
//! `cargo xtask web [出力先]` で、ブラウザー版のページを作る。計算部分を wasm にビルドし、
//! 画面と合わせて 1 つの HTML ファイルに埋め込むので、サーバーを立てなくても、ファイルを
//! 直接開けば動く。

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use surfit_view::page::Page;

const TARGET: &str = "wasm32-unknown-unknown";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_none_or(|command| command != "web") {
        eprintln!("使い方: cargo xtask web [出力先]");
        return ExitCode::FAILURE;
    }
    match web(&args.next().map_or("out/web".into(), PathBuf::from)) {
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

/// ブラウザー版のページを `out` に作る。
fn web(out: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("ワークスペースの中にある");
    let wasm = STANDARD.encode(compile(root)?);
    let asset = |name: &str| {
        let path = root.join("crates/surfit-web/assets").join(name);
        std::fs::read_to_string(&path).map_err(|e| format!("{} を読めません: {e}", path.display()))
    };
    let html = Page {
        intro: "点群と初期曲面を選ぶと、点と曲面の対応付けと制御点の計算を交互に繰り返して、連続に接続した Bézier 曲面を当てはめます。計算はブラウザーの中だけで行い、データは送信しません。",
        list: "結果",
        above: &asset("settings.html")?,
        aside: &asset("aside.html")?,
        style: &asset("app.css")?,
        script: &[asset("engine.js")?, asset("app.js")?].concat(),
        data: &[("worker", &asset("worker.js")?), ("wasm", &wasm)],
        ..Page::default()
    }
    .render();
    std::fs::create_dir_all(out)?;
    let page = out.join("index.html");
    std::fs::write(&page, html)?;
    Ok(page)
}

/// 計算部分を wasm にビルドする。
fn compile(root: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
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
        .args(["--profile", "wasm", "--target", TARGET, "--target-dir"])
        .arg(&target)
        .env("CARGO_ENCODED_RUSTFLAGS", flags)
        .status()?;
    if !status.success() {
        return Err(format!(
            "wasm をビルドできません。ターゲットがなければ `rustup target add {TARGET}` で追加してください"
        )
        .into());
    }
    let wasm = std::fs::read(target.join(TARGET).join("wasm/surfit_web.wasm"))?;
    for path in [home.as_deref(), Some(root)].into_iter().flatten() {
        let path = path.as_os_str().as_encoded_bytes();
        if wasm.windows(path.len()).any(|window| window == path) {
            return Err("wasm に手元のディレクトリ名が残っています".into());
        }
    }
    Ok(wasm)
}
