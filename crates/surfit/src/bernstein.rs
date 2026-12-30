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

//! Bernstein 多項式と Bézier 曲線の基本演算。
//!
//! いずれも `t ∈ [0, 1]` の外側でも多項式としてそのまま評価できる。再パラメータ化の
//! 反復では、パラメータが定義域の外へ出ることがあるためである。

use crate::Vec3;

/// `n` 次 Bernstein 多項式 `B^n_0(t), …, B^n_n(t)` の値。
pub fn basis(n: usize, t: f64) -> Vec<f64> {
    let mut b = vec![0.0; n + 1];
    b[0] = 1.0;
    for r in 1..=n {
        for i in (1..=r).rev() {
            b[i] = (1.0 - t) * b[i] + t * b[i - 1];
        }
        b[0] *= 1.0 - t;
    }
    b
}

/// Bernstein 多項式の値と 1 階・2 階導関数。
///
/// `d/dt B^n_i = n (B^{n-1}_{i-1} - B^{n-1}_i)` を繰り返し適用する。
pub fn basis_derivatives(n: usize, t: f64) -> [Vec<f64>; 3] {
    let differentiate = |lower: &[f64], degree: usize| -> Vec<f64> {
        (0..=degree)
            .map(|i| {
                let left = if i > 0 { lower[i - 1] } else { 0.0 };
                let right = if i < degree { lower[i] } else { 0.0 };
                degree as f64 * (left - right)
            })
            .collect()
    };
    let first = if n >= 1 {
        differentiate(&basis(n - 1, t), n)
    } else {
        vec![0.0]
    };
    let second = if n >= 2 {
        differentiate(&differentiate(&basis(n - 2, t), n - 1), n)
    } else {
        vec![0.0; n + 1]
    };
    [basis(n, t), first, second]
}

/// Bézier 曲線を `t = c` で 2 本に細分割する（de Casteljau のアルゴリズム）。
///
/// 区間 `[0, c]` と `[c, 1]` に対応する制御点列を返す。
pub fn subdivide(points: &[Vec3], c: f64) -> (Vec<Vec3>, Vec<Vec3>) {
    let mut work = points.to_vec();
    let mut left = Vec::with_capacity(points.len());
    let mut right = Vec::with_capacity(points.len());
    while let (Some(&first), Some(&last)) = (work.first(), work.last()) {
        left.push(first);
        right.push(last);
        work = work.windows(2).map(|w| w[0].lerp(&w[1], c)).collect();
    }
    right.reverse();
    (left, right)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(points: &[Vec3], t: f64) -> Vec3 {
        basis(points.len() - 1, t)
            .iter()
            .zip(points)
            .map(|(b, p)| p * *b)
            .sum()
    }

    #[test]
    fn basis_is_a_partition_of_unity() {
        for n in 0..6 {
            for t in [-0.3, 0.0, 0.25, 0.7, 1.0, 1.4] {
                let sum: f64 = basis(n, t).iter().sum();
                assert!((sum - 1.0).abs() < 1e-12, "n={n} t={t}");
            }
        }
    }

    #[test]
    fn derivatives_match_finite_differences() {
        let h = 1e-5;
        for n in 1..6 {
            for t in [-0.2, 0.0, 0.4, 1.0, 1.1] {
                let [_, d1, d2] = basis_derivatives(n, t);
                let (lo, mid, hi) = (basis(n, t - h), basis(n, t), basis(n, t + h));
                for i in 0..=n {
                    assert!((d1[i] - (hi[i] - lo[i]) / (2.0 * h)).abs() < 1e-6);
                    assert!((d2[i] - (hi[i] - 2.0 * mid[i] + lo[i]) / (h * h)).abs() < 1e-3);
                }
            }
        }
    }

    #[test]
    fn subdivision_reproduces_both_halves() {
        let points = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 2.0, -1.0),
            Vec3::new(3.0, -1.0, 0.5),
            Vec3::new(4.0, 1.0, 2.0),
        ];
        let c = 0.3;
        let (left, right) = subdivide(&points, c);
        for s in [0.0, 0.2, 0.5, 0.9, 1.0] {
            assert!((curve(&left, s) - curve(&points, c * s)).norm() < 1e-12);
            assert!((curve(&right, s) - curve(&points, c + (1.0 - c) * s)).norm() < 1e-12);
        }
    }
}
