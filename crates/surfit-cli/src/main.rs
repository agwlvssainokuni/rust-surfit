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

//! 点群に Bézier 曲面を当てはめ、過程と結果を可視化するコマンド。

mod demo;

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};
use surfit::job::Initial;
use surfit::samples::Shape;
use surfit::shapes::{Enclosure, Kind};
use surfit::{Domain, FitResult, Job, points};
use surfit_view::{Scene, figure, report};

#[derive(Parser)]
#[command(name = "surfit", version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 組み込みの実験をすべて実行し、ビューアと図を作る
    Demo {
        /// 出力先のディレクトリ
        #[arg(short, long, default_value = "out/demo")]
        out: PathBuf,
    },
    /// 点群ファイルに曲面を当てはめる
    Fit(FitArgs),
    /// 実験用の点群を標準出力に書き出す
    Sample(SampleArgs),
}

#[derive(Args)]
struct FitArgs {
    /// 点群ファイル（1 行に 1 点、x y z を空白またはカンマで区切る）
    points: PathBuf,
    /// 初期曲面の形
    #[arg(
        short,
        long,
        value_enum,
        default_value = "plane",
        conflicts_with = "surface"
    )]
    initial: InitialShape,
    /// 初期曲面を、以前に出力した surface.json から読み込む
    #[arg(long, value_name = "FILE")]
    surface: Option<PathBuf>,
    /// パッチの分割数。平面では面内の 2 方向、円筒と樽では円周と高さの順
    #[arg(short, long, value_name = "KxL", value_parser = parse_patches, default_value = "2x2", conflicts_with = "surface")]
    patches: [usize; 2],
    /// 高さ方向のパッチの境目（円筒と樽のみ）。例: 0,1,5,9,13
    #[arg(
        long,
        value_delimiter = ',',
        allow_hyphen_values = true,
        conflicts_with = "surface"
    )]
    breaks: Option<Vec<f64>>,
    /// 円筒・樽の半径（省略時は点群を囲む大きさ）
    #[arg(long, conflicts_with = "surface")]
    radius: Option<f64>,
    /// 平面の法線、または円筒・樽の中心軸の向き
    #[arg(long, value_enum, default_value = "z", conflicts_with = "surface")]
    axis: Direction,
    /// 曲面の次数
    #[arg(long, default_value_t = 3, conflicts_with = "surface")]
    degree: usize,
    /// 当てはめの前に、u 方向の K 番目のパッチを局所パラメータ T で分割する（繰り返し可）
    #[arg(long, value_name = "K:T", value_parser = parse_split)]
    split_u: Vec<(usize, f64)>,
    /// 当てはめの前に、v 方向の L 番目のパッチを局所パラメータ T で分割する（繰り返し可）
    #[arg(long, value_name = "L:T", value_parser = parse_split)]
    split_v: Vec<(usize, f64)>,
    /// 開いた境界を初期曲面の位置に固定する
    #[arg(long)]
    fix_boundary: bool,
    /// 境界の外側にある点を、延長した面ではなく境界上の最近点に対応付ける
    #[arg(long)]
    clamp: bool,
    /// 平均二乗誤差の変化がこの値を下回ったら収束とみなす
    #[arg(long, default_value_t = 1e-5)]
    tolerance: f64,
    /// 反復回数の上限
    #[arg(long, default_value_t = 100)]
    max_iterations: usize,
    /// 出力先のディレクトリ
    #[arg(short, long, default_value = "out/fit")]
    out: PathBuf,
}

#[derive(Clone, Copy, ValueEnum)]
enum InitialShape {
    /// 点群の広がりに合わせた長方形
    Plane,
    /// 点群を囲む円筒
    Cylinder,
    /// 両端を 1 点に絞った円筒
    Barrel,
}

#[derive(Clone, Copy, ValueEnum)]
enum Direction {
    X,
    Y,
    Z,
}

#[derive(Args)]
struct SampleArgs {
    /// 形
    #[arg(value_enum)]
    shape: SampleShape,
    /// 1 方向の点の数（glass では 16 区画それぞれについての数）
    #[arg(short, default_value_t = 24)]
    n: usize,
    /// 各座標に加える測定誤差の大きさ
    #[arg(long, default_value_t = 0.0)]
    noise: f64,
    /// 乱数の種
    #[arg(long, default_value_t = 1)]
    seed: u64,
}

#[derive(Clone, Copy, ValueEnum)]
enum SampleShape {
    /// z = 2 sin x sin y
    Sine,
    /// 半径 10 の球面
    Sphere,
    /// ワイングラス
    Glass,
}

fn parse_patches(text: &str) -> Result<[usize; 2], String> {
    text.split_once(['x', '×'])
        .and_then(|(k, l)| Some([k.parse().ok()?, l.parse().ok()?]))
        .filter(|[k, l]| *k > 0 && *l > 0)
        .ok_or_else(|| "2x3 のように、1 以上の整数を x で区切ってください".to_string())
}

fn parse_split(text: &str) -> Result<(usize, f64), String> {
    text.split_once(':')
        .and_then(|(k, t)| Some((k.parse().ok()?, t.parse().ok()?)))
        .ok_or_else(|| "0:0.5 のように、パッチ番号と位置を : で区切ってください".to_string())
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Demo { out } => run_demo(&out),
        Command::Fit(args) => run_fit(&args),
        Command::Sample(args) => {
            let shape = match args.shape {
                SampleShape::Sine => Shape::Sine,
                SampleShape::Sphere => Shape::Sphere,
                SampleShape::Glass => Shape::Glass,
            };
            let points = shape.points(args.n, args.noise, args.seed);
            print!("{}", points::format(&points));
            Ok(())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("エラー: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_demo(out: &Path) -> Result<(), Box<dyn Error>> {
    let scenes = demo::scenes()?;
    let comparisons = demo::comparisons()?;
    std::fs::create_dir_all(out)?;
    for (i, scene) in scenes.iter().enumerate() {
        for result in &scene.stages {
            print_outcome(&scene.title, result);
        }
        write(
            out,
            &format!("scene-{}.svg", i + 1),
            &figure::stages(scene, Default::default()),
        )?;
    }
    for (i, comparison) in comparisons.iter().enumerate() {
        for run in &comparison.runs {
            print_outcome(&format!("{} {}", comparison.title, run.label), &run.result);
        }
        write(
            out,
            &format!("comparison-{}.svg", i + 1),
            &figure::convergence(comparison),
        )?;
    }
    write(out, "index.html", &report::render(&scenes, &comparisons))?;
    println!(
        "{} をブラウザーで開いてください",
        out.join("index.html").display()
    );
    Ok(())
}

fn run_fit(args: &FitArgs) -> Result<(), Box<dyn Error>> {
    let points = points::parse(&read(&args.points)?)?;
    let result = job(args)?.run(&points, &stopwatch())?;
    let title = args.points.file_stem().map_or_else(
        || "点群".to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    print_outcome(&title, &result);

    std::fs::create_dir_all(&args.out)?;
    let surface = serde_json::to_string_pretty(&result.last().surface)?;
    write(&args.out, "surface.json", &surface)?;
    let scene = Scene::new(title, "", points, result);
    write(
        &args.out,
        "stages.svg",
        &figure::stages(&scene, Default::default()),
    )?;
    write(&args.out, "index.html", &report::render(&[scene], &[]))?;
    println!("{} に出力しました", args.out.display());
    Ok(())
}

/// 引数を当てはめの条件に直す。
fn job(args: &FitArgs) -> Result<Job, Box<dyn Error>> {
    let initial = match &args.surface {
        Some(path) => Initial::Surface(
            serde_json::from_str(&read(path)?)
                .map_err(|e| format!("{} を読めません: {e}", path.display()))?,
        ),
        None => Initial::Shape(Enclosure {
            kind: match args.initial {
                InitialShape::Plane => Kind::Plane,
                InitialShape::Cylinder => Kind::Cylinder,
                InitialShape::Barrel => Kind::Barrel,
            },
            degree: args.degree,
            patches: args.patches,
            axis: args.axis as usize,
            breaks: args.breaks.clone(),
            radius: args.radius,
        }),
    };
    Ok(Job {
        initial,
        split_u: args.split_u.clone(),
        split_v: args.split_v.clone(),
        fix_boundary: args.fix_boundary,
        domain: if args.clamp {
            Domain::Clamp
        } else {
            Domain::Extend
        },
        tolerance: args.tolerance,
        max_iterations: args.max_iterations,
    })
}

/// 呼び出した時点からの経過時間を返す時計。
fn stopwatch() -> impl Fn() -> Duration {
    let start = Instant::now();
    move || start.elapsed()
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{} を読めません: {e}", path.display()))
}

fn write(directory: &Path, name: &str, content: &str) -> std::io::Result<()> {
    std::fs::write(directory.join(name), content)
}

fn print_outcome(title: &str, result: &FitResult) {
    let step = result.last();
    let outcome = if result.converged {
        "収束"
    } else {
        "未収束"
    };
    println!(
        "{title}: {} 回で{outcome}、平均二乗誤差 {:.3e}、最大二乗誤差 {:.3e}、{:.1} ms",
        result.iterations(),
        step.error.mean,
        step.error.max,
        result.elapsed().as_secs_f64() * 1e3
    );
    if step.truncated > 0 {
        println!(
            "  点が足りず決めきれない自由度が {} 個あり、そこは直前の形を保っています",
            step.truncated
        );
    }
}
