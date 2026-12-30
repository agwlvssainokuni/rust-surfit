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

//! 実験用のデータ点を生成する。

use crate::Vec3;
use serde::Deserialize;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// 再現性のある小さな擬似乱数生成器（SplitMix64）。
#[derive(Debug, Clone)]
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// `[low, high)` の一様乱数。
    pub fn uniform(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        low + (high - low) * ((z >> 11) as f64 / (1u64 << 53) as f64)
    }
}

/// 実験用の点群の形。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// `z = 2 sin x sin y`
    Sine,
    /// 半径 10 の球面
    Sphere,
    /// 不規則に置いた点からなるワイングラス
    Glass,
}

impl Shape {
    /// 測定誤差 `±noise` を加えた点群を作る。
    ///
    /// `n` は 1 方向の点の数。[`Shape::Glass`] では 16 区画それぞれについての数。
    pub fn points(self, n: usize, noise: f64, seed: u64) -> Vec<Vec3> {
        let mut random = Random::new(seed);
        let mut points = match self {
            Shape::Sine => sine_product(n),
            Shape::Sphere => sphere(10.0, n),
            Shape::Glass => wine_glass(n, 0.5, &mut random),
        };
        add_noise(&mut points, noise, &mut random);
        points
    }
}

/// 区間 `[low, high]` を `n` 等分した各小区間の中点。
fn midpoints(low: f64, high: f64, n: usize) -> impl Iterator<Item = f64> + Clone {
    (0..n).map(move |i| low + (high - low) * (i as f64 + 0.5) / n as f64)
}

/// `z = 2 sin x sin y`（`-π ≤ x, y ≤ π`）の上の `n × n` 点。
pub fn sine_product(n: usize) -> Vec<Vec3> {
    midpoints(-PI, PI, n)
        .flat_map(|x| midpoints(-PI, PI, n).map(move |y| Vec3::new(x, y, 2.0 * x.sin() * y.sin())))
        .collect()
}

/// 原点を中心とする球面の上の `n × n` 点（経度・緯度について等間隔）。
pub fn sphere(radius: f64, n: usize) -> Vec<Vec3> {
    midpoints(0.0, TAU, n)
        .flat_map(|longitude| {
            midpoints(0.0, PI, n).map(move |polar| {
                Vec3::new(
                    radius * polar.sin() * longitude.cos(),
                    radius * polar.sin() * longitude.sin(),
                    -radius * polar.cos(),
                )
            })
        })
        .collect()
}

/// ワイングラスの断面の境目の高さ（台・脚・丸い底・側面）。
pub const WINE_GLASS_BREAKS: [f64; 5] = [0.0, 1.0, 5.0, 9.0, 13.0];

/// ワイングラスの断面。`part` は下から 0..4、`t` はその中の位置 `[0, 1]`。
/// 戻り値は `(半径, 高さ)`。
fn wine_glass_profile(part: usize, t: f64) -> (f64, f64) {
    match part {
        0 => (4.0 - 3.5 * t, t),
        1 => (0.5, 1.0 + 4.0 * t),
        2 => (
            4.0 * (t * FRAC_PI_2).sin(),
            9.0 - 4.0 * (t * FRAC_PI_2).cos(),
        ),
        _ => (4.0, 9.0 + 4.0 * t),
    }
}

/// `z` 軸のまわりの回転体であるワイングラスの上の点。
///
/// 円周を 4 等分、断面を 4 つの部分に分けた 16 区画に、それぞれ `n × n` 点を置く。
/// `jitter` は区画内の格子点をずらす量で、0 なら規則的な格子、1 なら格子間隔いっぱいまで
/// 不規則にずらす。
pub fn wine_glass(n: usize, jitter: f64, random: &mut Random) -> Vec<Vec3> {
    let mut points = Vec::with_capacity(16 * n * n);
    let mut position = |i: usize| (i as f64 + 0.5 + jitter * random.uniform(-0.5, 0.5)) / n as f64;
    for part in 0..4 {
        for quarter in 0..4 {
            for i in 0..n {
                for j in 0..n {
                    let angle = (quarter as f64 + position(i)) * FRAC_PI_2;
                    let (radius, height) = wine_glass_profile(part, position(j));
                    points.push(Vec3::new(
                        radius * angle.cos(),
                        radius * angle.sin(),
                        height,
                    ));
                }
            }
        }
    }
    points
}

/// 各座標に `±amplitude` の一様な測定誤差を加える。
pub fn add_noise(points: &mut [Vec3], amplitude: f64, random: &mut Random) {
    for x in points.iter_mut().flat_map(|p| p.iter_mut()) {
        *x += random.uniform(-amplitude, amplitude);
    }
}

/// `z` 軸のまわりの `order` 回対称性を利用して、点を `order` 倍に増やす。
///
/// 対称だと分かっている物体では、回転した写しを加えることで測定誤差の偏りを減らせる。
pub fn rotational_copies(points: &[Vec3], order: usize) -> Vec<Vec3> {
    (0..order)
        .flat_map(|copy| {
            let (sin, cos) = (TAU * copy as f64 / order as f64).sin_cos();
            points
                .iter()
                .map(move |p| Vec3::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y, p.z))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generators_produce_points_on_the_shapes() {
        assert_eq!(sine_product(12).len(), 144);
        assert!(
            sphere(10.0, 8)
                .iter()
                .all(|p| (p.norm() - 10.0).abs() < 1e-12)
        );
        let glass = wine_glass(6, 0.5, &mut Random::new(3));
        assert_eq!(glass.len(), 576);
        assert!(glass.iter().all(|p| (0.0..=13.0).contains(&p.z)));
    }

    #[test]
    fn rotational_copies_preserve_radius_and_height() {
        let points = [Vec3::new(1.0, 2.0, 3.0)];
        let copies = rotational_copies(&points, 4);
        assert_eq!(copies.len(), 4);
        assert!((copies[1] - Vec3::new(-2.0, 1.0, 3.0)).norm() < 1e-12);
    }

    #[test]
    fn random_numbers_are_reproducible_and_bounded() {
        let draw = || {
            let mut random = Random::new(42);
            (0..1000)
                .map(|_| random.uniform(-0.1, 0.1))
                .collect::<Vec<_>>()
        };
        assert_eq!(draw(), draw());
        assert!(draw().iter().all(|x| (-0.1..0.1).contains(x)));
    }
}
