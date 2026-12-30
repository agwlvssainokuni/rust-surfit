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
/** DOM の小道具と、数値の書式。 */
const Dom = (() => {
  const $ = (id) => document.getElementById(id);
  /** CSS 変数の値。 */
  const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

  function element(tag, attributes = {}, ...children) {
    const svg = ["svg", "g", "line", "path", "circle", "text", "tspan", "rect"].includes(tag);
    const node = svg ? document.createElementNS("http://www.w3.org/2000/svg", tag) : document.createElement(tag);
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
    node.append(...children);
    return node;
  }
  function format(x) {
    if (x === 0) return "0";
    return x >= 0.01 && x < 1000 ? String(Number(x.toPrecision(3))) : x.toExponential(2).replace("e", "×10^");
  }
  /** 指数を上付きにした数値。 */
  function formatted(x) {
    const [mantissa, exponent] = format(x).split("^");
    const span = element("span", {}, mantissa);
    if (exponent !== undefined) span.append(element("sup", { style: "font-size:.7em;line-height:0" }, exponent.replace("-", "−")));
    return span;
  }

  return { $, css, element, formatted };
})();
