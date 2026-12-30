//! ビューアに渡すデータ。`assets/viewer.js` が読む形式を決める。

use crate::Scene;
use serde::Serialize;
use surfit::{Axis, Vec3};

/// 1 つの場面。JSON にしてビューアの `Viewer.add` に渡す。
#[derive(Serialize)]
pub struct SceneData {
    title: String,
    description: String,
    points: Vec<f32>,
    frames: Vec<FrameData>,
    converged: bool,
    /// 最後の反復で、点が足りず決めきれなかった自由度の数。
    truncated: usize,
    milliseconds: f64,
}

#[derive(Serialize)]
struct FrameData {
    /// 曲面を分割した回数。
    stage: usize,
    /// その段階に入ってからの反復回数。
    iteration: usize,
    u: AxisData,
    v: AxisData,
    /// 全パッチの制御点。
    net: Vec<f32>,
    /// 各データ点の `(u, v)`。
    params: Vec<f32>,
    mean: f64,
    max: f64,
}

#[derive(Serialize)]
struct AxisData {
    degree: usize,
    spans: Vec<f64>,
    closed: bool,
}

impl SceneData {
    pub fn new(scene: &Scene) -> Self {
        Self {
            title: scene.title.clone(),
            description: scene.description.clone(),
            points: flatten(&scene.points),
            frames: scene
                .frames()
                .map(|([stage, iteration], step)| {
                    let (u, v) = (step.surface.u_axis(), step.surface.v_axis());
                    let net: Vec<Vec3> = (0..u.patches())
                        .flat_map(|k| (0..v.patches()).map(move |l| (k, l)))
                        .flat_map(|(k, l)| step.surface.patch(k, l).iter().copied())
                        .collect();
                    FrameData {
                        stage,
                        iteration,
                        u: axis_data(u),
                        v: axis_data(v),
                        net: flatten(&net),
                        params: step.params.iter().flatten().map(|&t| round(t)).collect(),
                        mean: step.error.mean,
                        max: step.error.max,
                    }
                })
                .collect(),
            converged: scene.stages.iter().all(|r| r.converged),
            truncated: scene.stages.last().map_or(0, |r| r.last().truncated),
            milliseconds: scene
                .stages
                .iter()
                .map(|r| r.elapsed().as_secs_f64() * 1e3)
                .sum(),
        }
    }
}

fn axis_data(axis: &Axis) -> AxisData {
    AxisData {
        degree: axis.degree(),
        spans: axis.spans().to_vec(),
        closed: axis.is_closed(),
    }
}

fn flatten(points: &[Vec3]) -> Vec<f32> {
    points
        .iter()
        .flat_map(|p| p.iter())
        .map(|&x| round(x))
        .collect()
}

/// 表示には十分な桁数に丸めて、ファイルを小さくする。
fn round(x: f64) -> f32 {
    ((x * 1e5).round() / 1e5) as f32
}
