//! ブラウザーから呼び出す、当てはめの窓口。
//!
//! 要求と応答は JSON の文字列で受け渡す（[`answer`]）。wasm では、これを次の約束で公開する。
//!
//! 1. 呼び出し側は `allocate(長さ)` で得た場所に、要求を UTF-8 で書き込む。
//! 2. `handle(場所, 長さ)` を呼ぶと、応答を渡すために `surfit.respond(場所, 長さ)` が 1 回だけ
//!    呼び返される。
//!
//! 呼び出し側は、ほかに `surfit.now()`（ミリ秒の時計）と `surfit.report(場所, 長さ)`（panic の
//! 内容の受け取り）を用意する。

use serde::{Deserialize, Serialize};
use surfit::samples::Shape;
use surfit::shapes::Enclosure;
use surfit::viz::Scene;
use surfit::viz::html::SceneData;
use surfit::{Domain, Error, FitOptions, Surface, fit, io};

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
enum Request {
    /// 実験用の点群を作る。
    Sample {
        shape: Shape,
        n: usize,
        noise: f64,
        seed: u64,
    },
    /// 点群に曲面を当てはめる。
    Fit(Box<FitRequest>),
}

#[derive(Deserialize)]
struct FitRequest {
    /// [`io::parse_points`] の形式の点群。
    points: String,
    initial: Initial,
    /// 当てはめの前に行う分割。`(パッチ番号, 局所パラメータ)` の並び。
    #[serde(default)]
    split_u: Vec<(usize, f64)>,
    #[serde(default)]
    split_v: Vec<(usize, f64)>,
    fix_boundary: bool,
    clamp: bool,
    tolerance: f64,
    max_iterations: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Initial {
    /// 点群に合わせて置く。
    Shape(Enclosure),
    /// 以前の当てはめで得た曲面を使う。
    Surface(Surface),
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Response {
    Points(String),
    Fit(Box<Fitted>),
    Error(String),
}

#[derive(Serialize)]
struct Fitted {
    scene: SceneData,
    /// 分割を済ませた初期曲面。
    initial: Surface,
    /// 当てはめた曲面。
    surface: Surface,
}

/// JSON の要求に JSON で答える。失敗は `{"error": 説明}` で知らせる。
pub fn answer(request: &str) -> String {
    let response = match serde_json::from_str(request) {
        Ok(Request::Sample {
            shape,
            n,
            noise,
            seed,
        }) => Response::Points(io::format_points(&shape.points(n, noise, seed))),
        Ok(Request::Fit(request)) => match run(*request) {
            Ok(fitted) => Response::Fit(Box::new(fitted)),
            Err(error) => Response::Error(error.to_string()),
        },
        Err(error) => Response::Error(format!("要求を読めません: {error}")),
    };
    serde_json::to_string(&response).expect("応答は必ず JSON に変換できる")
}

fn run(request: FitRequest) -> Result<Fitted, Error> {
    let points = io::parse_points(&request.points)?;
    let mut initial = match request.initial {
        Initial::Shape(enclosure) => enclosure.surface(&points)?,
        Initial::Surface(surface) => surface,
    };
    for (k, t) in request.split_u {
        initial = initial.split_u(k, t)?;
    }
    for (l, t) in request.split_v {
        initial = initial.split_v(l, t)?;
    }
    let options = FitOptions {
        tolerance: request.tolerance,
        max_iterations: request.max_iterations,
        fixed: if request.fix_boundary {
            initial.boundary()
        } else {
            Vec::new()
        },
        domain: if request.clamp {
            Domain::Clamp
        } else {
            Domain::Extend
        },
        ..FitOptions::default()
    };
    let result = fit::fit(&points, initial.clone(), &options)?;
    let surface = result.last().surface.clone();
    Ok(Fitted {
        scene: SceneData::new(&Scene::new("", "", points, result)),
        initial,
        surface,
    })
}

#[cfg(target_arch = "wasm32")]
mod exports {
    #[link(wasm_import_module = "surfit")]
    unsafe extern "C" {
        safe fn respond(text: *const u8, length: usize);
        safe fn report(text: *const u8, length: usize);
    }

    /// 要求を書き込む場所を確保する。[`handle`] に渡すと解放される。
    #[unsafe(no_mangle)]
    extern "C" fn allocate(length: usize) -> *mut u8 {
        Box::into_raw(vec![0_u8; length].into_boxed_slice()).cast()
    }

    /// 要求を処理し、応答を `respond` に渡す。
    ///
    /// # Safety
    ///
    /// `request` は `allocate(length)` で得たもので、まだ `handle` に渡していないこと。
    #[unsafe(no_mangle)]
    unsafe extern "C" fn handle(request: *mut u8, length: usize) {
        std::panic::set_hook(Box::new(|info| {
            let text = info.to_string();
            report(text.as_ptr(), text.len());
        }));
        let slice = std::ptr::slice_from_raw_parts_mut(request, length);
        // SAFETY: 呼び出し側の約束により、allocate で確保した領域の唯一の所有者になる。
        let request = unsafe { Box::from_raw(slice) };
        let response = super::answer(&String::from_utf8_lossy(&request));
        respond(response.as_ptr(), response.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn ask(request: Value) -> Value {
        serde_json::from_str(&answer(&request.to_string())).unwrap()
    }

    fn sine_request() -> Value {
        let sample =
            json!({ "command": "sample", "shape": "sine", "n": 16, "noise": 0, "seed": 1 });
        json!({
            "command": "fit",
            "points": ask(sample)["points"],
            "initial": { "shape": {
                "kind": "plane", "degree": 3, "patches": [1, 1], "axis": 2, "breaks": null, "radius": null,
            } },
            "fix_boundary": false,
            "clamp": false,
            "tolerance": 1e-5,
            "max_iterations": 100,
        })
    }

    #[test]
    fn a_result_can_be_split_and_refined() {
        let mut request = sine_request();
        let coarse = &ask(request.clone())["fit"];
        assert_eq!(coarse["scene"]["converged"], true);

        // 分割しただけでは形が変わらないので、続きは前の誤差から始まる。
        request["initial"] = json!({ "surface": coarse["surface"] });
        request["split_u"] = json!([[0, 0.5]]);
        request["split_v"] = json!([[0, 0.5]]);
        let fine = &ask(request)["fit"];
        let mean = |fitted: &Value, frame: usize| {
            fitted["scene"]["frames"][frame]["mean"].as_f64().unwrap()
        };
        let frames = |fitted: &Value| fitted["scene"]["frames"].as_array().unwrap().len();
        let before = mean(coarse, frames(coarse) - 1);
        assert!((mean(fine, 0) - before).abs() < 1e-3 * before);
        assert!(mean(fine, frames(fine) - 1) < before);
        assert_eq!(fine["initial"]["u"]["spans"], json!([0.5, 0.5]));
    }

    #[test]
    fn problems_are_answered_in_words() {
        let mut unreadable = sine_request();
        unreadable["points"] = json!("1 2 3\n4 five 6\n");
        let mut empty = sine_request();
        empty["points"] = json!("");
        let mut outside = sine_request();
        outside["split_u"] = json!([[9, 0.5]]);
        for request in [unreadable, empty, outside, json!({ "command": "unknown" })] {
            let response = ask(request);
            assert!(!response["error"].as_str().unwrap().is_empty());
        }
    }
}
