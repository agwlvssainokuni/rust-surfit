/*
 * Copyright 2026 agwlvssainokuni
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
/* 計算済みの結果を見せるページ。 */
{
  const { $, element, formatted } = Dom;
  const data = JSON.parse($("report-data").textContent);

  data.scenes.forEach((scene) => Viewer.add(scene));
  // 見ている場所を URL に残し、再読み込みや共有で同じところに戻れるようにする。
  const [scene, frame] = location.hash.slice(1).split("/").map(Number);
  Viewer.on("show", ({ index, frame }) => history.replaceState(null, "", `#${index}/${frame}`));
  Viewer.open(data.scenes[scene] ? scene : 0, frame > 0 ? frame : 0);

  for (const comparison of data.comparisons) {
    const palette = comparison.ordered
      ? ["--ordinal-1", "--ordinal-2", "--ordinal-3", "--ordinal-4"]
      : ["--series-1", "--series-2", "--series-3"];
    // 色は使い回さない。色数を超える系列は表だけに載せる。
    const drawn = comparison.runs.slice(0, palette.length);
    const { node } = Chart.line({
      title: comparison.title, width: 540, height: 250, first: 1,
      series: drawn.map((run, i) => ({ label: run.label, color: `var(${palette[i]})`, values: run.mean })),
    });
    const table = element("table");
    Chart.table(table, ["条件", "パッチ", "点数", "平均二乗誤差", "最大二乗誤差", "反復", "制御点の計算", "再パラメータ化"], comparison.runs.map((run) => [
      run.label, run.patches.join("×"), String(run.points), formatted(run.mean.at(-1)), formatted(run.max.at(-1)),
      run.mean.length + (run.converged ? "" : "（未収束）"), `${run.fit_ms.toFixed(2)} ms/回`, `${run.reparam_ms.toFixed(2)} ms/回`,
    ]));
    $("comparisons").append(element("figure", { class: "card chart", style: "margin:0" },
      element("h3", {}, comparison.title), element("p", { class: "note", style: "font-size:12px" }, comparison.description), node,
      element("details", {}, element("summary", {}, "数値を表で見る"), element("div", { class: "scroll" }, table))));
  }
}
