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
/* 点群と条件を選んで当てはめるページ。 */
{
  const { $, element, formatted } = Dom;
  const form = $("settings");
  const field = form.elements;

  const PRESETS = {
    glass: { n: 6, kind: "cylinder", k: 4, l: 4, breaks: "0, 1, 5, 9, 13", fixed: false },
    sine: { n: 24, kind: "plane", k: 2, l: 2, breaks: "", fixed: false },
    sphere: { n: 16, kind: "barrel", k: 4, l: 2, breaks: "", fixed: true },
    file: { breaks: "" },
  };
  const COUNT = { glass: "16 区画の各辺の点", sine: "1 辺の点の数", sphere: "1 周の点の数" };
  const KIND = { plane: "平面", cylinder: "円筒", barrel: "樽" };
  let file = null;

  function applyPreset() {
    for (const [name, value] of Object.entries({ axis: "2", radius: "", ...PRESETS[field.source.value] })) {
      if (typeof value === "boolean") field[name].checked = value;
      else field[name].value = value;
    }
    arrange();
  }
  function breaks() {
    const parts = field.breaks.value.split(/[\s,、，]+/).filter(Boolean);
    return field.kind.value === "plane" || parts.length === 0 ? null : parts.map(Number);
  }
  /** 選んだ内容に合わせて、使わない欄を隠す。 */
  function arrange() {
    const fromFile = field.source.value === "file", tube = field.kind.value !== "plane";
    const visible = { file: fromFile, sample: !fromFile, tube };
    for (const node of form.querySelectorAll("[data-for]")) {
      node.hidden = !visible[node.dataset.for];
      for (const input of node.querySelectorAll("input")) input.disabled = node.hidden;
    }
    $("count-label").textContent = COUNT[field.source.value] ?? "";
    $("axis-label").textContent = tube ? "中心軸" : "法線の向き";
    $("patches-label").textContent = tube ? "円周 × 高さ" : "パッチ数";
    field.k.min = tube ? 2 : 1;
    const list = breaks();
    field.l.disabled = list !== null;
    if (list) field.l.value = Math.max(1, list.length - 1);
    const ascending = list?.every((x, i) => Number.isFinite(x) && (i === 0 || x > list[i - 1]));
    field.breaks.setCustomValidity(list && (list.length < 2 || !ascending) ? "2 つ以上の数を、小さい順に、カンマか空白で区切ってください" : "");
  }
  function setStatus(...content) { $("status").replaceChildren(...content); }
  function setBusy(busy) {
    for (const id of ["run", "split-restart", "split-continue"]) $(id).disabled = busy;
    $("cancel").disabled = !busy;
    form.setAttribute("aria-busy", busy);
  }
  async function busily(work) {
    setBusy(true);
    setStatus("計算中…");
    try {
      const scene = await work();
      setStatus(scene.converged ? "収束しました。平均二乗誤差 " : "反復の上限に達しました。平均二乗誤差 ", formatted(scene.frames.at(-1).mean));
    } catch (error) {
      setStatus(error.message);
    }
    setBusy(false);
  }

  /* ---------- 当てはめ ---------- */

  const KEEP = 12;
  let serial = 0;

  function show(scene) {
    const index = Viewer.add(scene);
    // 古い結果から順に捨てて、メモリーを使い続けないようにする。
    if (index >= KEEP) Viewer.remove(index - KEEP);
    Viewer.open(index, scene.frames.length - 1);
    return scene;
  }
  async function fitFromForm() {
    const name = field.source.value, count = field.n.value, noise = Number(field.noise.value);
    if (name === "file" && !file) throw new Error("点群のファイルを選んでください");
    const points = name === "file" ? file.text
      : (await Engine.ask({ command: "sample", shape: name, n: Number(count), noise, seed: Number(field.seed.value) })).points;
    const kind = field.kind.value;
    const job = {
      initial: { shape: {
        kind, degree: Number(field.degree.value), patches: [Number(field.k.value), Number(field.l.value)],
        axis: Number(field.axis.value), breaks: breaks(),
        radius: kind === "plane" || field.radius.value === "" ? null : Number(field.radius.value),
      } },
      fix_boundary: field.fixed.checked, domain: field.clamp.checked ? "clamp" : "extend",
      tolerance: Number(field.tolerance.value), max_iterations: Number(field.limit.value),
    };
    const { fit } = await Engine.ask({ command: "fit", points, job });
    const data = name === "file" ? file.name : field.source.selectedOptions[0].textContent + (noise > 0 ? `（±${noise}）` : "");
    const conditions = [
      `${KIND[kind]}を初期曲面とし、${job.initial.shape.patches.join("×")} 枚を当てはめました。`,
      job.fix_boundary ? "縁は固定しています。" : "縁は自由に動きます。",
    ];
    return show({
      ...fit.scene, title: `${++serial}. ${data}・${KIND[kind]} ${job.initial.shape.patches.join("×")}`,
      description: conditions.join(""), kind, data, cloud: points, job, initial: fit.initial, surface: fit.surface,
    });
  }
  async function fitAfterSplit(restart) {
    const before = Viewer.scene;
    const { axis, patch, at } = chosen(), direction = $("split-axis").selectedOptions[0].textContent;
    const refit = (surface, changes = {}) => Engine.ask({
      command: "fit", points: before.cloud, job: { ...before.job, ...changes, initial: { surface }, [`split_${axis}`]: [[patch, at]] },
    });
    const { fit } = await refit(restart ? before.initial : before.surface);
    const base = restart ? 0 : before.frames.at(-1).stage + 1;
    const last = fit.scene.frames.at(-1);
    return show({
      ...fit.scene,
      frames: [...(restart ? [] : before.frames), ...fit.scene.frames.map((f) => ({ ...f, stage: f.stage + base }))],
      milliseconds: fit.scene.milliseconds + (restart ? 0 : before.milliseconds),
      title: `${++serial}. ${before.data}・${KIND[before.kind]} ${last.u.spans.length}×${last.v.spans.length}（${restart ? "分割してやり直し" : "分割して継続"}）`,
      description: `${direction}の ${patch + 1} 番目のパッチを ${at} の位置で分け、${restart ? "初期曲面から当てはめ直しました。" : "前の結果から続けました。"}`,
      kind: before.kind, data: before.data, cloud: before.cloud, job: before.job, surface: fit.surface,
      // 続けた結果をさらに「最初からやり直す」ときも、同じ分け方の初期曲面から始める。
      initial: restart ? fit.initial : (await refit(before.initial, { max_iterations: 0 })).fit.initial,
    });
  }

  /* ---------- 曲面の分割 ---------- */

  /** 線で示している分割の位置。示していなければ null。 */
  let shown = null;
  const chosen = () => ({ axis: $("split-axis").value, patch: Number($("split-patch").value), at: Number($("split-at").value) });
  function listPatches() {
    const frame = Viewer.scene.frames.at(-1), selected = $("split-patch").value;
    const count = frame[$("split-axis").value].spans.length;
    $("split-patch").replaceChildren(...Array.from({ length: count }, (_, i) => element("option", { value: i }, `${i + 1} 番目`)));
    if (Number(selected) < count) $("split-patch").value = selected || "0";
  }
  function preview(visible) {
    shown = visible ? chosen() : null;
    $("split-value").textContent = $("split-at").value;
    Viewer.showCut(shown);
  }
  Viewer.on("open", (scene) => {
    const tube = scene.kind !== "plane";
    $("split-axis").options[0].textContent = tube ? "円周方向" : "u 方向";
    $("split-axis").options[1].textContent = tube ? "高さ方向" : "v 方向";
    listPatches();
    if (shown) preview(true);
  });
  const split = $("split");
  const active = () => split.matches(":hover") || split.contains(document.activeElement);
  for (const name of ["pointerenter", "pointerleave", "focusin", "input"]) split.addEventListener(name, (event) => {
    if (event.target === $("split-axis")) listPatches();
    preview(active());
  });
  split.addEventListener("focusout", (event) => preview(split.matches(":hover") || split.contains(event.relatedTarget)));
  $("split-restart").addEventListener("click", () => busily(() => fitAfterSplit(true)));
  $("split-continue").addEventListener("click", () => busily(() => fitAfterSplit(false)));

  /* ---------- ファイル ---------- */

  function save(name, text) {
    const link = element("a", { href: URL.createObjectURL(new Blob([text])), download: name });
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 10000);
  }
  $("save-surface").addEventListener("click", () => save("surface.json", JSON.stringify(Viewer.scene.surface, null, 2)));
  $("save-points").addEventListener("click", () => save("points.xyz", Viewer.scene.cloud));

  async function load(chosenFile) {
    if (!chosenFile) return;
    file = { name: chosenFile.name, text: await chosenFile.text() };
    $("file-name").textContent = file.name;
    if (field.source.value !== "file") { field.source.value = "file"; applyPreset(); }
    setStatus("初期曲面を選んで「当てはめる」を押してください");
  }
  $("choose").addEventListener("click", () => $("file").click());
  $("file").addEventListener("change", (event) => load(event.target.files[0]));
  // 枠の外に落としても、ブラウザーがファイルを開いてページを離れないようにする。
  for (const name of ["dragover", "drop"]) document.addEventListener(name, (event) => event.preventDefault());
  document.addEventListener("dragover", (event) => form.classList.toggle("dropping", form.contains(event.target)));
  document.addEventListener("dragleave", (event) => { if (!event.relatedTarget) form.classList.remove("dropping"); });
  form.addEventListener("drop", (event) => { form.classList.remove("dropping"); load(event.dataTransfer.files[0]); });

  field.source.addEventListener("change", applyPreset);
  form.addEventListener("input", arrange);
  form.addEventListener("submit", (event) => { event.preventDefault(); if (!Engine.busy) busily(fitFromForm); });
  form.addEventListener("invalid", () => setStatus("入力を確認してください"), true);
  $("cancel").addEventListener("click", Engine.cancel);

  applyPreset();
  busily(fitFromForm);
}
