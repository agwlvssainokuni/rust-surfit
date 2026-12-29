//! 対話的なビューア。
//!
//! ひな型 `assets/viewer.html` に計算結果を JSON として埋め込む。外部のファイルや
//! ネットワークには依存しないので、できあがった 1 つのファイルだけで閲覧できる。
//! [`render_extended`] は、場面を後から増やすページの土台として使う。

use super::{Comparison, Scene};
use crate::axis::Axis;
use crate::{Error, Vec3};
use serde::Serialize;

const TEMPLATE: &str = include_str!("../../assets/viewer.html");
const PLACEHOLDER: &str = "/*DATA*/";
const EXTENSION: &str = "<!--EXTENSION-->";

#[derive(Serialize)]
struct Document {
    scenes: Vec<SceneData>,
    comparisons: Vec<ComparisonData>,
}

/// ビューアが読む形式の [`Scene`]。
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

#[derive(Serialize)]
struct ComparisonData {
    title: String,
    description: String,
    ordered: bool,
    runs: Vec<RunData>,
}

#[derive(Serialize)]
struct RunData {
    label: String,
    points: usize,
    patches: [usize; 2],
    mean: Vec<f64>,
    max: Vec<f64>,
    converged: bool,
    fit_ms: f64,
    reparam_ms: f64,
}

/// ビューアの HTML を作る。
pub fn render(scenes: &[Scene], comparisons: &[Comparison]) -> Result<String, Error> {
    page(scenes, comparisons, "")
}

/// 場面のないビューアの末尾に、HTML の断片 `extension` を加えたページを作る。
///
/// 断片の中のスクリプトは、ビューアの `addScene` に [`SceneData`] を渡して場面を増やせる。
pub fn render_extended(extension: &str) -> Result<String, Error> {
    page(&[], &[], extension)
}

fn page(scenes: &[Scene], comparisons: &[Comparison], extension: &str) -> Result<String, Error> {
    let document = Document {
        scenes: scenes.iter().map(SceneData::new).collect(),
        comparisons: comparisons.iter().map(comparison_data).collect(),
    };
    let json = serde_json::to_string(&document)
        .map_err(|e| Error::invalid(format!("JSON に変換できません: {e}")))?;
    // 見出しなどに "</script>" が含まれていても、要素が途中で閉じないようにする。
    Ok(TEMPLATE.replacen(EXTENSION, extension, 1).replacen(
        PLACEHOLDER,
        &json.replace('<', "\\u003c"),
        1,
    ))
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

fn comparison_data(comparison: &Comparison) -> ComparisonData {
    ComparisonData {
        title: comparison.title.clone(),
        description: comparison.description.clone(),
        ordered: comparison.ordered,
        runs: comparison
            .runs
            .iter()
            .map(|run| {
                let errors = || run.result.steps[1..].iter().map(|s| s.error);
                RunData {
                    label: run.label.clone(),
                    points: run.points,
                    patches: run.patches,
                    mean: errors().map(|e| e.mean).collect(),
                    max: errors().map(|e| e.max).collect(),
                    converged: run.result.converged,
                    fit_ms: run.mean_fit_time().as_secs_f64() * 1e3,
                    reparam_ms: run.mean_reparam_time().as_secs_f64() * 1e3,
                }
            })
            .collect(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FitOptions, fit, samples, shapes};

    #[test]
    fn embeds_parsable_data_safely() {
        let points = samples::sine_product(6);
        let initial = shapes::plane([-3.0, 3.0], [-3.0, 3.0], 0.0, 3, [1, 1]).unwrap();
        let result = fit::fit(&points, initial, &FitOptions::default()).unwrap();
        let frames = result.steps.len();
        let title = "</script><b>場面";
        let html = render(&[Scene::new(title, "", points, result)], &[]).unwrap();
        assert!(!html.contains(PLACEHOLDER));
        assert!(!html.contains(EXTENSION));

        let open = "<script id=\"data\" type=\"application/json\">";
        let start = html.find(open).unwrap() + open.len();
        let end = start + html[start..].find("</script>").unwrap();
        let data: serde_json::Value = serde_json::from_str(&html[start..end]).unwrap();
        let scene = &data["scenes"][0];
        assert_eq!(scene["title"], title);
        assert_eq!(scene["points"].as_array().unwrap().len(), 36 * 3);
        assert_eq!(scene["frames"].as_array().unwrap().len(), frames);
        assert_eq!(scene["frames"][0]["net"].as_array().unwrap().len(), 16 * 3);
    }
}
