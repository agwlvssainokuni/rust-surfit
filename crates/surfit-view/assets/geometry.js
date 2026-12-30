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
/** 制御点から、描画に使う頂点を計算する。DOM にも WebGL にも触れない。 */
const Geometry = (() => {
  function bernstein(n, t) {
    const b = new Array(n + 1).fill(0);
    b[0] = 1;
    for (let r = 1; r <= n; r++) {
      for (let i = r; i > 0; i--) b[i] = (1 - t) * b[i] + t * b[i - 1];
      b[0] *= 1 - t;
    }
    return b;
  }
  function bernsteinSlope(n, t) {
    const lower = bernstein(n - 1, t);
    return Array.from({ length: n + 1 }, (_, i) => n * ((i > 0 ? lower[i - 1] : 0) - (i < n ? lower[i] : 0)));
  }
  function locate(axis, t) {
    const total = axis.spans.reduce((a, b) => a + b, 0);
    if (axis.closed) t = ((t % total) + total) % total;
    let k = 0;
    while (k < axis.spans.length - 1 && t >= axis.spans[k]) t -= axis.spans[k++];
    return [k, t / axis.spans[k]];
  }
  function combine(net, offset, bu, bv, out, at) {
    let x = 0, y = 0, z = 0, c = offset;
    for (const wu of bu) for (const wv of bv) {
      const w = wu * wv;
      x += w * net[c++]; y += w * net[c++]; z += w * net[c++];
    }
    out[at] = x; out[at + 1] = y; out[at + 2] = z;
  }

  /** `axis`（"u" か "v"）方向の `patch` 番目のパッチを位置 `at` で横切る線。 */
  function isoline(frame, net, { axis, patch, at }) {
    const [m, n] = [frame.u.degree, frame.v.degree];
    const [K, L] = [frame.u.spans.length, frame.v.spans.length];
    const across = axis === "u" ? L : K, R = 24;
    const out = new Float32Array(across * R * 6), p = [0, 0, 0];
    for (let other = 0; other < across; other++) for (let i = 0; i <= R; i++) {
      const [k, l, s, t] = axis === "u" ? [patch, other, at, i / R] : [other, patch, i / R, at];
      combine(net, (k * L + l) * (m + 1) * (n + 1) * 3, bernstein(m, s), bernstein(n, t), p, 0);
      const start = (other * R + i) * 6;
      if (i < R) out.set(p, start);
      if (i > 0) out.set(p, start - 3);
    }
    return out;
  }

  /** 分割の仕方だけで決まる、頂点のつながり方。 */
  function topology(frame) {
    const [m, n] = [frame.u.degree, frame.v.degree];
    const [K, L] = [frame.u.spans.length, frame.v.spans.length];
    const R = K * L > 16 ? 8 : 12;
    const triangles = [], lines = [], borders = [], net = [];
    const chain = (list, base, count, step) => { for (let i = 0; i < count; i++) list.push(base + i * step, base + (i + 1) * step); };
    for (let patch = 0; patch < K * L; patch++) {
      const base = patch * (R + 1) * (R + 1);
      for (let i = 0; i < R; i++) for (let j = 0; j < R; j++) {
        const a = base + i * (R + 1) + j, b = a + R + 1;
        triangles.push(a, b, a + 1, b, b + 1, a + 1);
      }
      for (let i = 0; i <= R; i += R / 4) {
        const list = i === 0 || i === R ? borders : lines;
        chain(list, base + i * (R + 1), R, 1);
        chain(list, base + i, R, R + 1);
      }
      const corner = patch * (m + 1) * (n + 1);
      for (let i = 0; i <= m; i++) chain(net, corner + i * (n + 1), n, 1);
      for (let j = 0; j <= n; j++) chain(net, corner + j, m, n + 1);
    }
    return { key: [m, n, K, L].join(), R, triangles: new Uint32Array(triangles), lines, borders, net };
  }

  /** ある反復の時点での、描画に必要な頂点の座標。 */
  function build(frame, points) {
    const shape = topology(frame);
    const { R } = shape;
    const [m, n] = [frame.u.degree, frame.v.degree];
    const patches = frame.u.spans.length * frame.v.spans.length;
    const size = (m + 1) * (n + 1) * 3;
    // 法線は、極のように退化した端を避けて、わずかに内側で求める。
    const inset = (i) => Math.min(Math.max(i / R, 1e-3), 1 - 1e-3);
    const table = (f, degree, at) => Array.from({ length: R + 1 }, (_, i) => f(degree, at(i)));
    const plain = (i) => i / R;
    const [bu, bv] = [table(bernstein, m, plain), table(bernstein, n, plain)];
    const [nu, nv] = [table(bernstein, m, inset), table(bernstein, n, inset)];
    const [du, dv] = [table(bernsteinSlope, m, inset), table(bernsteinSlope, n, inset)];
    const positions = new Float32Array(patches * (R + 1) ** 2 * 3);
    const normals = new Float32Array(positions.length);
    const s = [0, 0, 0], t = [0, 0, 0];
    let at = 0;
    for (let patch = 0; patch < patches; patch++) {
      for (let i = 0; i <= R; i++) for (let j = 0; j <= R; j++, at += 3) {
        combine(frame.net, patch * size, bu[i], bv[j], positions, at);
        combine(frame.net, patch * size, du[i], nv[j], s, 0);
        combine(frame.net, patch * size, nu[i], dv[j], t, 0);
        const x = s[1] * t[2] - s[2] * t[1], y = s[2] * t[0] - s[0] * t[2], z = s[0] * t[1] - s[1] * t[0];
        const length = Math.hypot(x, y, z) || 1;
        normals[at] = x / length; normals[at + 1] = y / length; normals[at + 2] = z / length;
      }
    }
    const feet = new Float32Array(points.length);
    const distances = new Float32Array(points.length / 3);
    for (let i = 0; i < distances.length; i++) {
      const [k, a] = locate(frame.u, frame.params[2 * i]);
      const [l, b] = locate(frame.v, frame.params[2 * i + 1]);
      combine(frame.net, (k * frame.v.spans.length + l) * size, bernstein(m, a), bernstein(n, b), feet, 3 * i);
      distances[i] = Math.hypot(feet[3 * i] - points[3 * i], feet[3 * i + 1] - points[3 * i + 1], feet[3 * i + 2] - points[3 * i + 2]);
    }
    return { shape, positions, normals, feet, distances, net: Float32Array.from(frame.net) };
  }
  /** 2 つの時点のあいだを補間する。分割の仕方が同じときだけ使える。 */
  function blend(a, b, t) {
    const mix = (p, q) => { const r = new Float32Array(p.length); for (let i = 0; i < r.length; i++) r[i] = p[i] + (q[i] - p[i]) * t; return r; };
    return {
      shape: b.shape, positions: mix(a.positions, b.positions), normals: mix(a.normals, b.normals),
      feet: mix(a.feet, b.feet), distances: mix(a.distances, b.distances), net: mix(a.net, b.net),
    };
  }

  return { build, blend, isoline };
})();
