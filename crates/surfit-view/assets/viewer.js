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
/** 場面を選び、反復をたどって見るビューア。ページごとの部品は、返り値の関数だけを使う。 */
const Viewer = (() => {
  const { $, element, formatted } = Dom;
  const calm = matchMedia("(prefers-reduced-motion: reduce)");

  /** 加えた順に並べた場面。取り除いたところは null にして、番号を保つ。 */
  const scenes = [];
  const listeners = { open: [], show: [] };
  const current = { scene: null, index: -1, frame: 0, points: null, geometry: null, bounds: null, range: [1e-3, 1], cache: [], chart: null, motion: 0, cut: null };

  const layers = () => Object.fromEntries([...document.querySelectorAll("#toggles input")].map((box) => [box.name, box.checked]));
  const renderer = Renderer.create($("view"), () => {
    const { geometry, points, bounds, range } = current;
    if (!geometry) return null;
    // 途中で分割する前の反復では、パッチの番号が最後の状態と合わないので描かない。
    const same = current.cut && geometry.shape.key === geometryAt(current.scene.frames.length - 1).shape.key;
    const cut = same ? Geometry.isoline(current.scene.frames[current.frame], geometry.net, current.cut) : null;
    return { geometry, points, bounds, range, layers: layers(), cut };
  });
  $("no-webgl").hidden = renderer.supported;
  $("scale").hidden = !renderer.supported;

  function labelOf({ stage, iteration }) {
    if (iteration === 0) return stage === 0 ? "初期曲面" : `${stage} 回目の分割`;
    return `${stage === 0 ? "" : "分割後の"}反復 ${iteration}`;
  }

  /** 場面を開き、`frame` 番目の状態を表示する。 */
  function open(index, frame = 0) {
    stop();
    const scene = scenes[index];
    Object.assign(current, { scene, index, points: Float32Array.from(scene.points), cache: [], geometry: null });
    $("viewer").classList.remove("empty");
    $("scene").value = index;
    $("description").textContent = scene.description;
    $("count").textContent = (scene.points.length / 3).toLocaleString("ja-JP");
    $("frame").max = scene.frames.length - 1;

    const low = [Infinity, Infinity, Infinity], high = [-Infinity, -Infinity, -Infinity];
    const first = geometryAt(0);
    for (const list of [current.points, first.positions]) list.forEach((x, i) => { low[i % 3] = Math.min(low[i % 3], x); high[i % 3] = Math.max(high[i % 3], x); });
    current.bounds = { center: low.map((x, i) => (x + high[i]) / 2), radius: Math.hypot(...low.map((x, i) => high[i] - x)) / 2 || 1 };
    // 距離の色分けは、場面を通して同じ目盛を使う。
    const decade = (x, f) => 10 ** f(Math.log10(Math.max(x, 1e-9)));
    const best = Math.min(...scene.frames.map((f) => f.mean));
    const worst = Math.max(...scene.frames.map((f) => f.max));
    current.range = [decade(Math.sqrt(best) / 3, Math.floor), decade(Math.sqrt(worst), Math.ceil)];
    if (current.range[0] >= current.range[1]) current.range[0] = current.range[1] / 10;
    $("scale-low").textContent = String(current.range[0]) + " 以下";
    $("scale-high").textContent = String(current.range[1]);

    const marks = scene.frames.flatMap((f, at) => (f.stage > 0 && f.iteration === 0 ? [{ at, label: "分割" }] : []));
    current.chart = Chart.line({
      title: "平均二乗誤差と最大二乗誤差の推移", width: 316, height: 210, first: 0, marks, onPick: (i) => { stop(); showFrame(i); },
      series: [
        { label: "平均二乗誤差", color: "var(--series-1)", values: scene.frames.map((f) => f.mean) },
        { label: "最大二乗誤差", color: "var(--series-2)", values: scene.frames.map((f) => f.max) },
      ],
    });
    $("history").replaceChildren(current.chart.node);
    const iterations = scene.frames.length - 1 - marks.length;
    $("outcome").textContent = `${iterations} 回の反復で${scene.converged ? "収束" : "打ち切り（未収束）"}。計算時間 ${scene.milliseconds.toFixed(0)} ミリ秒。`
      + (scene.truncated ? `点が足りず決めきれない自由度が ${scene.truncated} 個あり、そこは直前の形を保っています。` : "");
    Chart.table($("history-table"), ["", "平均二乗誤差", "最大二乗誤差"], scene.frames.map((f) => [labelOf(f), formatted(f.mean), formatted(f.max)]));
    showFrame(Math.min(frame, scene.frames.length - 1), false);
    listeners.open.forEach((listener) => listener(scene));
  }
  /** 場面を選択肢に加え、その番号を返す。 */
  function add(scene) {
    const index = scenes.push(scene) - 1;
    $("scene").append(element("option", { value: index }, scene.title));
    return index;
  }
  /** 場面を選択肢から取り除く。 */
  function remove(index) {
    scenes[index] = null;
    $("scene").querySelector(`option[value="${index}"]`)?.remove();
  }
  function geometryAt(i) {
    return (current.cache[i] ??= Geometry.build(current.scene.frames[i], current.points));
  }
  function showFrame(i, animate = true) {
    const { scene } = current;
    const frame = scene.frames[i];
    current.frame = i;
    $("frame").value = i;
    $("frame").setAttribute("aria-valuetext", labelOf(frame));
    $("position").textContent = `${i} / ${scene.frames.length - 1}`;
    $("frame-label").textContent = labelOf(frame);
    $("mean").replaceChildren(formatted(frame.mean));
    $("max").replaceChildren(formatted(frame.max));
    $("patches").textContent = `${frame.u.spans.length} × ${frame.v.spans.length}`;
    current.chart.select(i);
    [...$("history-table").tBodies[0].rows].forEach((row, n) => (n === i ? row.setAttribute("aria-current", "true") : row.removeAttribute("aria-current")));
    listeners.show.forEach((listener) => listener({ index: current.index, frame: i }));

    const [from, to] = [current.geometry, geometryAt(i)];
    const motion = ++current.motion;
    if (!animate || calm.matches || !from || from.shape.key !== to.shape.key) {
      current.geometry = to;
      renderer.redraw();
      return;
    }
    const begin = performance.now();
    const tick = (now) => {
      if (motion !== current.motion) return;
      const t = Math.min(1, Math.max(0, (now - begin) / 320));
      current.geometry = t < 1 ? Geometry.blend(from, to, t * t * (3 - 2 * t)) : to;
      renderer.draw();
      if (t < 1) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }

  let timer = 0;
  function stop() {
    clearInterval(timer);
    timer = 0;
    $("play").textContent = "再生";
  }
  function play() {
    const last = current.scene.frames.length - 1;
    if (current.frame === last) showFrame(0, false);
    $("play").textContent = "停止";
    timer = setInterval(() => {
      showFrame(current.frame + 1);
      if (current.frame === last) stop();
    }, 650);
  }

  $("play").addEventListener("click", () => (timer ? stop() : play()));
  $("frame").addEventListener("input", (e) => { stop(); showFrame(Number(e.target.value)); });
  $("scene").addEventListener("change", (e) => open(Number(e.target.value)));
  $("toggles").addEventListener("change", () => { $("scale").hidden = !renderer.supported || !layers().points; renderer.redraw(); });
  $("reset").addEventListener("click", renderer.home);

  /** 分割する位置 `{ axis, patch, at }` を線で示す。null なら消す。 */
  function showCut(cut) {
    current.cut = cut;
    renderer.redraw();
  }
  /** `open`（場面を開いた）と `show`（表示する反復が変わった）の知らせを受け取る。 */
  function on(type, listener) {
    listeners[type].push(listener);
  }

  return { add, remove, open, showCut, on, get scene() { return current.scene; } };
})();
