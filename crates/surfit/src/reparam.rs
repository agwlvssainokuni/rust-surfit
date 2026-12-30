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

//! パラメータ化: 各データ点に最も近い曲面上の点を求める。

use crate::Vec3;
use crate::surface::Surface;
use nalgebra::{Matrix2, Vector2};
use serde::{Deserialize, Serialize};

/// 曲面上の位置を表す大域パラメータ `(u, v)`。
pub type Param = [f64; 2];

/// 開いた境界の外側へ出ようとするパラメータの扱い。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Domain {
    /// 端のパッチを多項式としてそのまま延長し、定義域の外側でも反復を続ける。
    #[default]
    Extend,
    /// 定義域の中に留める。境界の外側にある点には、境界上の最近点を割り当てる。
    Clamp,
}

const MAX_STEPS: usize = 50;
const MAX_HALVINGS: usize = 30;

/// `start` から出発して、点 `x` に最も近い曲面上の点のパラメータを求める。
///
/// 二乗距離の停留条件
/// `[S(u, v) - x]·S_u = 0`, `[S(u, v) - x]·S_v = 0`
/// を 2 変数の Newton-Raphson 法で解く。前回のパラメータという良い初期値があるので、
/// 通常は数回で収束する。
///
/// 停留点には極大や鞍点もあるため、二乗距離が必ず減るように次の保護を加えている。
/// ヘッセ行列が正定値でないところでは Gauss-Newton 法の方向を使い、進みすぎて距離が
/// 増えるときは歩幅を半分にする。
///
/// 隣のパッチへの移動は、大域パラメータを使うので自然に処理される。
pub fn closest_parameter(surface: &Surface, x: &Vec3, start: Param, domain: Domain) -> Param {
    let axes = [surface.u_axis(), surface.v_axis()];
    let restrict = |p: Vector2<f64>| -> Vector2<f64> {
        Vector2::from_fn(|i, _| match domain {
            Domain::Extend => axes[i].wrap(p[i]),
            Domain::Clamp => axes[i].clamp(p[i]),
        })
    };
    let distance2 = |p: Vector2<f64>| (surface.point(p[0], p[1]) - x).norm_squared();

    let mut p = restrict(Vector2::from(start));
    let mut current = distance2(p);
    for _ in 0..MAX_STEPS {
        let d = surface.derivatives(p[0], p[1]);
        let r = d.point - x;
        let gradient = Vector2::new(r.dot(&d.du), r.dot(&d.dv));

        // 境界に接していて、なお外へ出ようとする方向は固定する。
        let blocked = |i: usize| {
            domain == Domain::Clamp
                && !axes[i].is_closed()
                && ((p[i] <= 0.0 && gradient[i] > 0.0)
                    || (p[i] >= axes[i].length() && gradient[i] < 0.0))
        };
        let active = [!blocked(0), !blocked(1)];

        let normal = Matrix2::new(
            d.du.dot(&d.du),
            d.du.dot(&d.dv),
            d.du.dot(&d.dv),
            d.dv.dot(&d.dv),
        );
        let curvature = Matrix2::new(r.dot(&d.duu), r.dot(&d.duv), r.dot(&d.duv), r.dot(&d.dvv));
        let Some(mut step) = newton_step(&normal, &curvature, &gradient, active) else {
            break;
        };
        // 1 回の反復で動くのは、短い方のスパン 1 つ分までに抑える。
        for i in 0..2 {
            let limit = axes[i]
                .spans()
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            if step[i].abs() > limit {
                step *= limit / step[i].abs();
            }
        }

        let mut improved = None;
        for _ in 0..MAX_HALVINGS {
            let candidate = restrict(p + step);
            let value = distance2(candidate);
            if value < current {
                improved = Some((candidate, value));
                break;
            }
            step *= 0.5;
        }
        let Some((next, value)) = improved else {
            break;
        };
        let small = (0..2).all(|i| step[i].abs() <= 1e-12 * axes[i].length());
        p = next;
        current = value;
        if small {
            break;
        }
    }
    [p[0], p[1]]
}

/// `active` な変数だけを動かす降下方向。動かせる変数がなければ `None`。
fn newton_step(
    normal: &Matrix2<f64>,
    curvature: &Matrix2<f64>,
    gradient: &Vector2<f64>,
    active: [bool; 2],
) -> Option<Vector2<f64>> {
    match active {
        [false, false] => None,
        [true, true] => {
            let hessian = normal + curvature;
            let scale = normal.trace();
            if let Some(cholesky) = hessian.cholesky()
                && cholesky.determinant() > 1e-12 * scale * scale
            {
                return Some(-cholesky.solve(gradient));
            }
            // 極のように接ベクトルが退化した点でも解けるよう、対角を少し持ち上げる。
            let damped = normal + Matrix2::identity() * (1e-6 * scale).max(f64::MIN_POSITIVE);
            damped.cholesky().map(|c| -c.solve(gradient))
        }
        _ => {
            let i = if active[0] { 0 } else { 1 };
            let hessian = normal[(i, i)] + curvature[(i, i)];
            let slope = if hessian > 0.0 {
                hessian
            } else {
                normal[(i, i)]
            };
            (slope > 0.0).then(|| {
                let mut step = Vector2::zeros();
                step[i] = -gradient[i] / slope;
                step
            })
        }
    }
}

/// 初期曲面に対するパラメータ化。
///
/// まだ前回のパラメータがないので、各パッチを格子状に標本化して出発点を探す。
///
/// 最も近い格子点から始めるだけでは足りない。細い筒のように面どうしが近いところでは、
/// 格子点が反対側の面にあり、そこから始めた反復は近くの極小で止まってしまう。そこで、
/// 隣のどの格子点よりも近い格子点（距離の谷）をすべて出発点として試し、最も近い点を選ぶ。
/// 比べるのは延長を含まない曲面の上の点どうしとし、選んだ後で `domain` に従って仕上げる。
pub fn initial_parameters(surface: &Surface, points: &[Vec3], domain: Domain) -> Vec<Param> {
    const PER_PATCH: usize = 8;
    const MAX_VALLEYS: usize = 12;
    let axes = [surface.u_axis(), surface.v_axis()];
    let [us, vs] = axes.map(|axis| -> Vec<f64> {
        axis.knots()
            .windows(2)
            .flat_map(|w| {
                let (start, span) = (w[0], w[1] - w[0]);
                (0..PER_PATCH).map(move |i| start + span * (i as f64 + 0.5) / PER_PATCH as f64)
            })
            .collect()
    });
    let params: Vec<Param> = us
        .iter()
        .flat_map(|&u| vs.iter().map(move |&v| [u, v]))
        .collect();
    let nodes: Vec<Vec3> = params.iter().map(|&[u, v]| surface.point(u, v)).collect();

    // 1 方向の両隣。閉じた方向では端と端が隣り合う。
    let beside = |i: usize, count: usize, closed: bool| {
        let previous = if i > 0 || closed {
            (i + count - 1) % count
        } else {
            i
        };
        let next = if i + 1 < count || closed {
            (i + 1) % count
        } else {
            i
        };
        [previous, i, next]
    };
    let (rows, columns) = (us.len(), vs.len());
    let neighbors: Vec<Vec<usize>> = (0..nodes.len())
        .map(|index| {
            let near_u = beside(index / columns, rows, axes[0].is_closed());
            let near_v = beside(index % columns, columns, axes[1].is_closed());
            near_u
                .iter()
                .flat_map(|a| near_v.map(|b| a * columns + b))
                .collect()
        })
        .collect();

    points
        .iter()
        .map(|x| {
            let distances: Vec<f64> = nodes.iter().map(|s| (s - x).norm_squared()).collect();
            let mut valleys: Vec<usize> = (0..nodes.len())
                .filter(|&i| neighbors[i].iter().all(|&j| distances[i] <= distances[j]))
                .collect();
            valleys.sort_by(|&a, &b| distances[a].total_cmp(&distances[b]));
            let (nearest, _) = valleys
                .into_iter()
                .take(MAX_VALLEYS)
                .map(|i| {
                    let p = closest_parameter(surface, x, params[i], Domain::Clamp);
                    (p, (surface.point(p[0], p[1]) - x).norm_squared())
                })
                .min_by(|(_, a), (_, b)| a.total_cmp(b))
                .expect("最も近い格子点は必ず谷になる");
            closest_parameter(surface, x, nearest, domain)
        })
        .collect()
}

/// 前回のパラメータを初期値として、すべての点を再パラメータ化する。
pub fn reparameterize(
    surface: &Surface,
    points: &[Vec3],
    params: &[Param],
    domain: Domain,
) -> Vec<Param> {
    points
        .iter()
        .zip(params)
        .map(|(x, &start)| closest_parameter(surface, x, start, domain))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fit, samples, shapes};

    #[test]
    fn projects_onto_a_plane() {
        let plane = shapes::plane([-1.0, 3.0], [0.0, 2.0], 0.5, 3, [2, 3]).unwrap();
        let x = Vec3::new(0.2, 1.7, 9.0);
        let [u, v] = initial_parameters(&plane, &[x], Domain::Extend)[0];
        assert!((plane.point(u, v) - Vec3::new(0.2, 1.7, 0.5)).norm() < 1e-9);
    }

    #[test]
    fn domain_decides_what_happens_outside_of_the_boundary() {
        let plane = shapes::plane([0.0, 1.0], [0.0, 1.0], 0.0, 3, [1, 1]).unwrap();
        let x = Vec3::new(1.5, 0.25, 1.0);
        let foot = |domain| {
            let [u, v] = initial_parameters(&plane, &[x], domain)[0];
            plane.point(u, v)
        };
        assert!((foot(Domain::Extend) - Vec3::new(1.5, 0.25, 0.0)).norm() < 1e-9);
        assert!((foot(Domain::Clamp) - Vec3::new(1.0, 0.25, 0.0)).norm() < 1e-9);
    }

    #[test]
    fn crosses_patch_borders_and_the_closed_seam() {
        let tube = shapes::cylinder(2.0, &[0.0, 1.0, 5.0], 3, 4).unwrap();
        let angle = 0.1_f64;
        let x = Vec3::new(3.0 * angle.cos(), 3.0 * angle.sin(), 0.9);
        // 継ぎ目の反対側かつ隣のパッチから出発する。
        let [u, v] = closest_parameter(&tube, &x, [3.8, 1.5], Domain::Extend);
        assert!(u > 0.0 && u < 0.2, "u = {u}");
        assert!((v - 0.9).abs() < 1e-3, "v = {v}");
    }

    #[test]
    fn residual_is_orthogonal_to_the_surface() {
        let tube = shapes::cylinder(2.0, &[0.0, 1.0, 5.0], 3, 4).unwrap();
        for step in 0..50 {
            let angle = step as f64 * 0.7;
            let radius = 0.5 + 0.1 * step as f64;
            let x = Vec3::new(
                radius * angle.cos(),
                radius * angle.sin(),
                step as f64 * 0.1,
            );
            let [u, v] = initial_parameters(&tube, &[x], Domain::Extend)[0];
            let d = tube.derivatives(u, v);
            let r = d.point - x;
            assert!(r.dot(&d.du).abs() < 1e-6 * d.du.norm());
            assert!(r.dot(&d.dv).abs() < 1e-6 * d.dv.norm());
            assert!((r.norm() - (radius - 2.0).abs()).abs() < 2e-2);
        }
    }

    /// 細い筒を持つ曲面で、反対側の面に対応付けてしまわないこと。
    #[test]
    fn a_fitted_thin_stem_can_be_parameterized_from_scratch() {
        let points = samples::wine_glass(6, 0.5, &mut samples::Random::new(1));
        let initial = shapes::cylinder(4.0, &samples::WINE_GLASS_BREAKS, 3, 4).unwrap();
        let result = fit::fit(&points, initial, &fit::FitOptions::default()).unwrap();
        let fitted = result.last();
        let params = initial_parameters(&fitted.surface, &points, Domain::Extend);
        let error = fit::SquaredError::measure(&fitted.surface, &points, &params);
        assert!(
            error.mean < 1.05 * fitted.error.mean,
            "{:e} > {:e}",
            error.mean,
            fitted.error.mean
        );
    }
}
