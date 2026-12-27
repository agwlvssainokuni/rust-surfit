//! 初期曲面。
//!
//! 初期曲面は、データ点の位相（どの点がどの点の隣にあるか）を人が教えるためのもので、
//! 形は大まかでよい。地形のようなデータには平面を、円柱に近い物体には円筒を使う。

use crate::axis::{Axis, Continuity};
use crate::fit::approximate;
use crate::surface::Surface;
use crate::{Error, Vec3};
use std::f64::consts::TAU;

/// 高さ `z` の水平な長方形。`patches` は `[x 方向, y 方向]` の分割数。
pub fn plane(
    x: [f64; 2],
    y: [f64; 2],
    z: f64,
    degree: usize,
    patches: [usize; 2],
) -> Result<Surface, Error> {
    let u = Axis::uniform(degree, patches[0], false)?;
    let v = Axis::uniform(degree, patches[1], false)?;
    let at = |range: [f64; 2], s: f64| range[0] + (range[1] - range[0]) * s;
    let (lu, lv) = (u.length(), v.length());
    approximate(u, v, |s, t| Vec3::new(at(x, s / lu), at(y, t / lv), z))
}

/// `z` 軸を中心とする円筒。
///
/// `u` は円周方向（閉じる）、`v` は高さ方向。`breaks` は高さ方向のパッチの境目で、
/// 間隔がそのまま連続条件の比になる。形が急に変わる高さに境目を合わせるとよい。
pub fn cylinder(
    radius: f64,
    breaks: &[f64],
    degree: usize,
    around: usize,
) -> Result<Surface, Error> {
    if breaks.len() < 2 {
        return Err(Error::invalid("高さ方向の境目は 2 つ以上必要です"));
    }
    if around < 2 {
        return Err(Error::invalid("円周方向は 2 枚以上のパッチが必要です"));
    }
    let spans = breaks.windows(2).map(|w| w[1] - w[0]).collect();
    let u = Axis::uniform(degree, around, true)?;
    let v = Axis::new(degree, spans, false, Continuity::G1)?;
    approximate(u, v, |s, t| {
        let angle = TAU * s / around as f64;
        Vec3::new(radius * angle.cos(), radius * angle.sin(), breaks[0] + t)
    })
}

/// 円筒の両端を軸上の 1 点に絞った、樽形の閉じた面。
///
/// 球のような閉じた形に使う。両端は極になるので、境界を固定して当てはめるとよい。
pub fn barrel(radius: f64, breaks: &[f64], degree: usize, around: usize) -> Result<Surface, Error> {
    let tube = cylinder(radius, breaks, degree, around)?;
    let columns = tube.v_axis().free_count();
    let mut coefficients = tube.coefficients().to_vec();
    for (index, c) in coefficients.iter_mut().enumerate() {
        if index % columns == 0 {
            *c = Vec3::new(0.0, 0.0, breaks[0]);
        } else if index % columns == columns - 1 {
            *c = Vec3::new(0.0, 0.0, breaks[breaks.len() - 1]);
        }
    }
    tube.with_coefficients(coefficients)
}

/// 区間 `[low, high]` を `n` 等分する境目。
pub fn even_breaks(low: f64, high: f64, n: usize) -> Vec<f64> {
    (0..=n)
        .map(|i| low + (high - low) * i as f64 / n as f64)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_is_exact() {
        let plane = plane([-1.0, 3.0], [0.0, 2.0], 0.5, 3, [2, 3]).unwrap();
        assert!((plane.point(0.0, 0.0) - Vec3::new(-1.0, 0.0, 0.5)).norm() < 1e-9);
        assert!((plane.point(0.5, 1.5) - Vec3::new(0.0, 1.0, 0.5)).norm() < 1e-9);
        assert!((plane.point(2.0, 3.0) - Vec3::new(3.0, 2.0, 0.5)).norm() < 1e-9);
    }

    #[test]
    fn cylinder_is_nearly_round_and_respects_breaks() {
        let tube = cylinder(4.0, &[0.0, 1.0, 5.0], 3, 4).unwrap();
        for step in 0..100 {
            let p = tube.point(step as f64 * 0.04, step as f64 * 0.05);
            assert!((p.xy().norm() - 4.0).abs() < 0.03);
            assert!((p.z - step as f64 * 0.05).abs() < 1e-9);
        }
    }

    #[test]
    fn barrel_closes_at_the_poles() {
        let barrel = barrel(10.0, &even_breaks(-10.0, 10.0, 2), 3, 4).unwrap();
        for u in [0.0, 1.3, 2.9] {
            assert!((barrel.point(u, 0.0) - Vec3::new(0.0, 0.0, -10.0)).norm() < 1e-9);
            assert!((barrel.point(u, 20.0) - Vec3::new(0.0, 0.0, 10.0)).norm() < 1e-9);
        }
    }
}
