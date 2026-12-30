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

//! コマンドとしての動作の検査。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use surfit::Surface;

fn surfit(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_surfit"))
        .args(args)
        .output()
        .unwrap()
}

/// テストごとの空の作業ディレクトリ。
fn workspace(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn sample(directory: &Path, args: &[&str]) -> String {
    let output = surfit(&[&["sample"], args].concat());
    assert!(output.status.success());
    let path = directory.join("points.xyz");
    std::fs::write(&path, output.stdout).unwrap();
    path.to_str().unwrap().to_string()
}

fn read_surface(directory: &Path) -> Surface {
    let text = std::fs::read_to_string(directory.join("surface.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn reports_its_version_under_the_command_name() {
    let output = surfit(&["--version"]);
    let expected = concat!("surfit ", env!("CARGO_PKG_VERSION"), "\n");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn fits_a_sampled_glass_and_writes_every_output() {
    let directory = workspace("glass");
    let points = sample(&directory, &["glass", "-n", "4", "--noise", "0.05"]);
    let out = directory.join("out");
    let output = surfit(&[
        "fit",
        &points,
        "--initial",
        "cylinder",
        "--patches",
        "4x4",
        "--breaks",
        "0,1,5,9,13",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{output:?}");
    let surface = read_surface(&out);
    assert!(surface.u_axis().is_closed());
    assert_eq!(surface.v_axis().spans(), [1.0, 4.0, 4.0, 4.0]);
    for name in ["index.html", "stages.svg"] {
        assert!(out.join(name).metadata().unwrap().len() > 1000);
    }
}

#[test]
fn a_saved_surface_can_be_split_and_refined() {
    let directory = workspace("refine");
    let points = sample(&directory, &["sine", "-n", "16"]);
    let (coarse, fine) = (directory.join("coarse"), directory.join("fine"));
    let output = surfit(&["fit", &points, "-p", "1x1", "-o", coarse.to_str().unwrap()]);
    assert!(output.status.success(), "{output:?}");
    let output = surfit(&[
        "fit",
        &points,
        "--surface",
        coarse.join("surface.json").to_str().unwrap(),
        "--split-u",
        "0:0.5",
        "--split-v",
        "0:0.25",
        "-o",
        fine.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{output:?}");
    let surface = read_surface(&fine);
    assert_eq!(surface.u_axis().spans(), [0.5, 0.5]);
    assert_eq!(surface.v_axis().spans(), [0.25, 0.75]);
}

#[test]
fn problems_are_reported_without_a_panic() {
    let directory = workspace("errors");
    let bad = directory.join("bad.xyz");
    std::fs::write(&bad, "1 2 3\n4 five 6\n").unwrap();
    let empty = directory.join("empty.xyz");
    std::fs::write(&empty, "# なし\n").unwrap();
    let points = sample(&directory, &["sine", "-n", "8"]);
    let cases: [&[&str]; 5] = [
        &["fit", bad.to_str().unwrap()],
        &["fit", empty.to_str().unwrap()],
        &["fit", "no-such-file.xyz"],
        &["fit", &points, "--split-u", "9:0.5"],
        &["fit", &points, "-i", "cylinder", "--breaks", "3,1"],
    ];
    for case in cases {
        let output = surfit(case);
        let message = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{case:?}: {message}");
        assert!(message.starts_with("エラー: "), "{case:?}: {message}");
    }
}
