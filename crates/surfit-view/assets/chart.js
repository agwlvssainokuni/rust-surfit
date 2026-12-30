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
/** 折れ線グラフと表。 */
const Chart = (() => {
  const { element, formatted } = Dom;

  const tooltip = element("div", { class: "tooltip", hidden: "" });
  document.body.append(tooltip);
  function showTooltip(x, y, title, rows) {
    tooltip.replaceChildren(element("em", {}, title), ...rows.map(({ color, value, label }) =>
      element("div", {}, element("i", { class: "key", style: `border-color:${color}` }), element("b", {}, formatted(value)), element("em", {}, label))));
    tooltip.hidden = false;
    const { width, height } = tooltip.getBoundingClientRect();
    tooltip.style.left = Math.max(8, x + 14 + width > innerWidth ? x - width - 14 : x + 14) + "px";
    tooltip.style.top = Math.max(8, Math.min(y - height / 2, innerHeight - height - 8)) + "px";
  }

  /**
   * 対数目盛の折れ線グラフ。`first` は左端の反復番号。
   * `{ node, select }` を返す。`select(i)` は、普段の印の位置を i 番目に移す。
   */
  function line({ series, first, title, width: W, height: H, marks = [], onPick }) {
    const box = { left: 40, right: 14, top: 14, bottom: 34 };
    const values = series.flatMap((s) => s.values).filter((v) => v > 0);
    const smallest = Math.min(...values);
    const low = Math.floor(Math.log10(smallest));
    const high = Math.max(low + 1, Math.ceil(Math.log10(Math.max(...values))));
    const count = Math.max(2, ...series.map((s) => s.values.length));
    const x = (i) => box.left + (W - box.left - box.right) * i / (count - 1);
    const level = (exponent) => H - box.bottom - (H - box.top - box.bottom) * (exponent - low) / (high - low);
    const y = (v) => level(Math.log10(Math.max(v, smallest)));
    const svg = element("svg", { viewBox: `0 0 ${W} ${H}`, tabindex: 0, role: "img", "aria-label": `${title}。左右の矢印キーで値を読めます。` });

    const every = Math.ceil((high - low) / 6);
    for (let d = low; d <= high; d++) {
      if ((d - low) % every) continue;
      svg.append(element("line", { x1: box.left, x2: W - box.right, y1: level(d), y2: level(d), stroke: d === low ? "var(--baseline)" : "var(--grid)" }));
      svg.append(element("text", { x: box.left - 6, y: level(d) + 4, "text-anchor": "end" }, "10", element("tspan", { dy: -4, style: "font-size:8px" }, String(d).replace("-", "−"))));
    }
    const step = [1, 2, 5, 10, 20, 50].find((s) => (count - 1) / s <= 9) ?? 100;
    for (let i = 0; i < count; i++) if ((i + first) % step === 0 || (step === 1)) {
      svg.append(element("text", { x: x(i), y: H - box.bottom + 16, "text-anchor": "middle" }, String(i + first)));
    }
    svg.append(element("text", { x: (box.left + W - box.right) / 2, y: H - 3, "text-anchor": "middle" }, "反復"));
    for (const { at, label } of marks) {
      svg.append(element("line", { x1: x(at), x2: x(at), y1: box.top, y2: H - box.bottom, stroke: "var(--text-secondary)", "stroke-width": 1.5, "stroke-dasharray": "6 4" }));
      svg.append(element("text", { x: x(at) + 5, y: box.top + 8 }, label));
    }
    const cursor = element("line", { y1: box.top, y2: H - box.bottom, stroke: "var(--text-secondary)", visibility: "hidden" });
    svg.append(cursor);
    for (const { values, color } of series) {
      svg.append(element("path", { d: values.map((v, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(""), fill: "none", stroke: color, "stroke-width": 2, "stroke-linejoin": "round", "stroke-linecap": "round" }));
    }
    const dots = series.map(({ values, color }) => {
      const dot = element("circle", { r: 5, fill: color, stroke: "var(--surface-1)", "stroke-width": 2 });
      svg.append(dot);
      return (i) => {
        const at = Math.min(i, values.length - 1);
        dot.setAttribute("cx", x(at)); dot.setAttribute("cy", y(values[at]));
      };
    });
    let rest = count - 1, hovered = null;
    const place = (i) => dots.forEach((move) => move(i));
    place(rest);
    const show = (i, px, py) => {
      hovered = i;
      cursor.setAttribute("x1", x(i)); cursor.setAttribute("x2", x(i)); cursor.setAttribute("visibility", "visible");
      place(i);
      const rows = series.filter((s) => i < s.values.length).map((s) => ({ color: s.color, value: s.values[i], label: s.label }));
      showTooltip(px, py, i + first === 0 ? "初期曲面" : `反復 ${i + first}`, rows);
    };
    const hide = () => { hovered = null; tooltip.hidden = true; cursor.setAttribute("visibility", "hidden"); place(rest); };
    const nearest = (event) => {
      const { left, width } = svg.getBoundingClientRect();
      const t = ((event.clientX - left) / width * W - box.left) / (W - box.left - box.right);
      return Math.max(0, Math.min(count - 1, Math.round(t * (count - 1))));
    };
    svg.addEventListener("pointermove", (e) => show(nearest(e), e.clientX, e.clientY));
    svg.addEventListener("pointerleave", hide);
    svg.addEventListener("blur", hide);
    svg.addEventListener("click", (e) => onPick?.(nearest(e)));
    svg.addEventListener("keydown", (e) => {
      const move = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
      if (e.key === "Enter" && hovered !== null) onPick?.(hovered);
      if (!move) return;
      e.preventDefault();
      const i = Math.max(0, Math.min(count - 1, (hovered ?? rest) + move));
      const area = svg.getBoundingClientRect();
      show(i, area.left + x(i) / W * area.width, area.top + area.height / 2);
    });
    const legend = element("div", { class: "legend" }, ...series.map((s) => element("span", {}, element("i", { class: "key", style: `border-color:${s.color}` }), s.label)));
    return { node: element("div", {}, ...(series.length > 1 ? [legend] : []), svg), select: (i) => { rest = i; if (hovered === null) place(i); } };
  }
  /** 表の中身を入れ替える。 */
  function table(node, headers, rows) {
    node.replaceChildren(
      element("thead", {}, element("tr", {}, ...headers.map((h) => element("th", { scope: "col" }, h)))),
      element("tbody", {}, ...rows.map((row) => element("tr", {}, ...row.map((cell) => element("td", {}, cell))))));
  }

  return { line, table };
})();
