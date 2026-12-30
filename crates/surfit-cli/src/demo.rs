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

//! `surfit demo` で実行する実験。

use crate::stopwatch;
use std::f64::consts::PI;
use surfit::job::Initial;
use surfit::samples::{self, Random};
use surfit::{Error, FitResult, Job, Surface, Vec3, shapes};
use surfit_view::{Comparison, Run, Scene};

const DEGREE: usize = 3;
const SPHERE_RADIUS: f64 = 10.0;
const NOISE: f64 = 0.1;
const SEED: u64 = 1;

/// 初期曲面を与えて当てはめる。
fn run(points: &[Vec3], initial: Surface, fix_boundary: bool) -> Result<FitResult, Error> {
    let job = Job {
        fix_boundary,
        ..Job::new(Initial::Surface(initial))
    };
    job.run(points, &stopwatch())
}

fn sine(n: usize, patches: usize, fix_boundary: bool) -> Result<(Vec<Vec3>, FitResult), Error> {
    let points = samples::sine_product(n);
    let initial = shapes::plane([-PI, PI], [-PI, PI], 0.0, DEGREE, [patches; 2])?;
    let result = run(&points, initial, fix_boundary)?;
    Ok((points, result))
}

fn sphere(n: usize, around: usize) -> Result<(Vec<Vec3>, FitResult), Error> {
    let points = samples::sphere(SPHERE_RADIUS, n);
    let breaks = shapes::even_breaks(-SPHERE_RADIUS, SPHERE_RADIUS, 2);
    let initial = shapes::barrel(SPHERE_RADIUS, &breaks, DEGREE, around)?;
    let result = run(&points, initial, true)?;
    Ok((points, result))
}

fn wine_glass(noise: f64, copies: usize) -> Result<(Vec<Vec3>, FitResult), Error> {
    let mut random = Random::new(SEED);
    let mut points = samples::wine_glass(6, 0.0, &mut random);
    samples::add_noise(&mut points, noise, &mut random);
    let points = samples::rotational_copies(&points, copies);
    let initial = shapes::cylinder(4.0, &samples::WINE_GLASS_BREAKS, DEGREE, 4)?;
    let result = run(&points, initial, false)?;
    Ok((points, result))
}

/// ビューアで再生する場面。
pub fn scenes() -> Result<Vec<Scene>, Error> {
    let (points, result) = sine(24, 2, false)?;
    let mut scenes = vec![Scene::new(
        "波形の面",
        "z = 2 sin x sin y の上の点に、平面を初期曲面として 2×2 枚を当てはめます。境界は自由に動くので、縁が少し波打ちます。",
        points,
        result,
    )];

    let (points, result) = sine(24, 2, true)?;
    scenes.push(Scene::new(
        "波形の面（境界を固定）",
        "縁にある制御点を初期曲面の位置に固定し、内側だけを当てはめます。誤差はやや増えますが、縁はまっすぐに保たれます。",
        points,
        result,
    ));

    let (points, coarse) = sine(24, 1, true)?;
    let split = coarse
        .last()
        .surface
        .split_u(0, 0.5)
        .and_then(|s| s.split_v(0, 0.5))?;
    let fine = run(&points, split, true)?;
    let mut refined = Scene::new(
        "波形の面（途中で分割）",
        "1 枚で収束させてから 2×2 枚に分割して続けます。分割しても形は変わらず、そこから誤差が下がります。ただし 1 枚のときの対応付けを引き継ぐので、最初から 2×2 枚で始めるほどには下がりません。",
        points,
        coarse,
    );
    refined.stages.push(fine);
    scenes.push(refined);

    let (points, result) = sphere(16, 4)?;
    scenes.push(Scene::new(
        "球面",
        "円筒の両端を 1 点に絞った樽形を初期曲面とし、円周方向に閉じた 4×2 枚を当てはめます。両極は固定します。",
        points,
        result,
    ));

    let (points, result) = wine_glass(0.0, 1)?;
    scenes.push(Scene::new(
        "ワイングラス",
        "円筒を初期曲面とし、4×4 枚を当てはめます。高さ方向のパッチの長さは 1 : 4 : 4 : 4 なので、継ぎ目の内分比もこれに合わせます。",
        points,
        result,
    ));

    let (points, result) = wine_glass(NOISE, 1)?;
    scenes.push(Scene::new(
        "ワイングラス（測定誤差 ±0.1）",
        "各座標に ±0.1 の誤差を加えた点への当てはめです。点の支えが片側にしかない縁に、ゆがみが集まります。",
        points,
        result,
    ));

    let (points, result) = wine_glass(NOISE, 4)?;
    scenes.push(Scene::new(
        "ワイングラス（測定誤差 ±0.1、対称性を利用）",
        "同じ誤差を含む点を、軸のまわりに 90° ずつ回した写しで 4 倍に増やしました。誤差がならされ、ゆがみが減ります。",
        points,
        result,
    ));
    Ok(scenes)
}

/// 条件を変えたときの収束の比較。
pub fn comparisons() -> Result<Vec<Comparison>, Error> {
    let entry =
        |label: String, patches: [usize; 2], (points, result): (Vec<Vec3>, FitResult)| Run {
            label,
            points: points.len(),
            patches,
            result,
        };
    let by_patches = |fix_boundary: bool| -> Result<Vec<Run>, Error> {
        (1..=4)
            .map(|k| {
                Ok(entry(
                    format!("{k}×{k} 枚"),
                    [k, k],
                    sine(24, k, fix_boundary)?,
                ))
            })
            .collect()
    };
    Ok(vec![
        Comparison {
            title: "波形の面: パッチ数".into(),
            description: "パッチが多いほど早く、小さな誤差に収束します。".into(),
            ordered: true,
            runs: by_patches(false)?,
        },
        Comparison {
            title: "波形の面: パッチ数（境界を固定）".into(),
            description: "境界を固定すると自由度が減り、とくに枚数が少ないときに誤差が残ります。"
                .into(),
            ordered: true,
            runs: by_patches(true)?,
        },
        Comparison {
            title: "波形の面: データ点の数（2×2 枚）".into(),
            description: "点を増やしても収束の仕方はほとんど変わらず、時間だけが増えます。".into(),
            ordered: true,
            runs: [12, 16, 20, 24]
                .into_iter()
                .map(|n| Ok(entry(format!("{} 点", n * n), [2, 2], sine(n, 2, false)?)))
                .collect::<Result<_, Error>>()?,
        },
        Comparison {
            title: "球面: 円周方向のパッチ数".into(),
            description: "3 枚で円周は十分に表せるので、それ以上増やしても誤差は変わりません。"
                .into(),
            ordered: true,
            runs: [2, 3, 4, 6]
                .into_iter()
                .map(|k| Ok(entry(format!("{k}×2 枚"), [k, 2], sphere(24, k)?)))
                .collect::<Result<_, Error>>()?,
        },
        Comparison {
            title: "ワイングラス: 測定誤差".into(),
            description: "誤差があると、残る距離は誤差の大きさで頭打ちになり、反復も長引きます。"
                .into(),
            ordered: false,
            runs: vec![
                entry("誤差なし".into(), [4, 4], wine_glass(0.0, 1)?),
                entry("±0.1".into(), [4, 4], wine_glass(NOISE, 1)?),
                entry("±0.1（対称性を利用）".into(), [4, 4], wine_glass(NOISE, 4)?),
            ],
        },
    ])
}
