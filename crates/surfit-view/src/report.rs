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

//! 計算済みの結果を見るためのページ。

use crate::data::SceneData;
use crate::page::{self, Page};
use crate::{Comparison, Scene};
use serde::Serialize;

/// 場面を再生し、条件の違いを比べられる HTML を作る。
///
/// 結果は HTML に埋め込むので、できあがった 1 つのファイルだけで閲覧できる。
pub fn render(scenes: &[Scene], comparisons: &[Comparison]) -> String {
    let data = ReportData {
        scenes: scenes.iter().map(SceneData::new).collect(),
        comparisons: comparisons.iter().map(comparison_data).collect(),
    };
    Page {
        intro: "点と曲面の対応付けと、制御点の計算を交互に繰り返して、連続に接続した Bézier 曲面を点群に収束させる過程です。",
        list: "場面",
        below: if comparisons.is_empty() {
            ""
        } else {
            include_str!("../assets/report.html")
        },
        style: include_str!("../assets/report.css"),
        script: include_str!("../assets/report.js"),
        data: &[("report-data", &page::json(&data))],
        ..Page::default()
    }
    .render()
}

/// `assets/report.js` が読むデータ。
#[derive(Serialize)]
struct ReportData {
    scenes: Vec<SceneData>,
    comparisons: Vec<ComparisonData>,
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

#[cfg(test)]
mod tests {
    use super::*;
    use surfit::{FitOptions, fit, samples, shapes};

    #[test]
    fn embeds_parsable_data_safely() {
        let points = samples::sine_product(6);
        let initial = shapes::plane([-3.0, 3.0], [-3.0, 3.0], 0.0, 3, [1, 1]).unwrap();
        let result = fit::fit(&points, initial, &FitOptions::default()).unwrap();
        let frames = result.steps.len();
        // データの中に、要素を閉じる文字列や差し込み位置の印があっても影響しない。
        let title = "</script><b>場面 {{script}}";
        let html = render(&[Scene::new(title, "", points, result)], &[]);

        let open = "<script id=\"report-data\" type=\"text/plain\">";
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
