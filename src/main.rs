//! 点群に Bézier 曲面を当てはめ、過程と結果を可視化するコマンド。

mod demo;

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use surfit::samples::{self, Random};
use surfit::shapes::{Enclosure, Kind};
use surfit::viz::{Scene, figure, html};
use surfit::{Domain, Error, FitOptions, FitResult, Surface, fit, io};

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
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
    initial: Initial,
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
enum Initial {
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
            print!("{}", io::format_points(&sample(&args)));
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

fn run_demo(out: &Path) -> Result<(), Error> {
    let scenes = demo::scenes()?;
    let comparisons = demo::comparisons()?;
    std::fs::create_dir_all(out)?;
    for (i, scene) in scenes.iter().enumerate() {
        for result in &scene.stages {
            report(&scene.title, result);
        }
        write(
            out,
            &format!("scene-{}.svg", i + 1),
            &figure::stages(scene, Default::default()),
        )?;
    }
    for (i, comparison) in comparisons.iter().enumerate() {
        for run in &comparison.runs {
            report(&format!("{} {}", comparison.title, run.label), &run.result);
        }
        write(
            out,
            &format!("comparison-{}.svg", i + 1),
            &figure::convergence(comparison),
        )?;
    }
    write(out, "index.html", &html::render(&scenes, &comparisons)?)?;
    println!(
        "{} をブラウザーで開いてください",
        out.join("index.html").display()
    );
    Ok(())
}

fn run_fit(args: &FitArgs) -> Result<(), Error> {
    let points = io::parse_points(&std::fs::read_to_string(&args.points)?)?;
    let mut initial = match &args.surface {
        Some(path) => serde_json::from_str::<Surface>(&std::fs::read_to_string(path)?)
            .map_err(|e| Error::Invalid(format!("{} を読めません: {e}", path.display())))?,
        None => initial_surface(args).surface(&points)?,
    };
    for &(k, t) in &args.split_u {
        initial = initial.split_u(k, t)?;
    }
    for &(l, t) in &args.split_v {
        initial = initial.split_v(l, t)?;
    }

    let options = FitOptions {
        tolerance: args.tolerance,
        max_iterations: args.max_iterations,
        fixed: if args.fix_boundary {
            initial.boundary()
        } else {
            Vec::new()
        },
        domain: if args.clamp {
            Domain::Clamp
        } else {
            Domain::Extend
        },
        ..FitOptions::default()
    };
    let result = fit::fit(&points, initial, &options)?;
    let title = args.points.file_stem().map_or_else(
        || "点群".to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    report(&title, &result);

    std::fs::create_dir_all(&args.out)?;
    let surface = serde_json::to_string_pretty(&result.last().surface)
        .map_err(|e| Error::Invalid(format!("曲面を JSON に変換できません: {e}")))?;
    write(&args.out, "surface.json", &surface)?;
    let scene = Scene::new(title, "", points, result);
    write(
        &args.out,
        "stages.svg",
        &figure::stages(&scene, Default::default()),
    )?;
    write(&args.out, "index.html", &html::render(&[scene], &[])?)?;
    println!("{} に出力しました", args.out.display());
    Ok(())
}

fn initial_surface(args: &FitArgs) -> Enclosure {
    let mut patches = args.patches;
    if let Some(breaks) = &args.breaks {
        patches[1] = breaks.len().saturating_sub(1);
    }
    Enclosure {
        kind: match args.initial {
            Initial::Plane => Kind::Plane,
            Initial::Cylinder => Kind::Cylinder,
            Initial::Barrel => Kind::Barrel,
        },
        degree: args.degree,
        patches,
        axis: args.axis as usize,
        breaks: args.breaks.clone(),
        radius: args.radius,
    }
}

fn sample(args: &SampleArgs) -> Vec<surfit::Vec3> {
    let mut random = Random::new(args.seed);
    let mut points = match args.shape {
        SampleShape::Sine => samples::sine_product(args.n),
        SampleShape::Sphere => samples::sphere(10.0, args.n),
        SampleShape::Glass => samples::wine_glass(args.n, 0.5, &mut random),
    };
    samples::add_noise(&mut points, args.noise, &mut random);
    points
}

fn write(directory: &Path, name: &str, content: &str) -> Result<(), Error> {
    Ok(std::fs::write(directory.join(name), content)?)
}

fn report(title: &str, result: &FitResult) {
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
