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
/** WebGL2 による 3 次元表示。 */
const Renderer = (() => {
  const { css } = Dom;

  /**
   * `canvas` への描画と、視点の操作を受け持つものを作る。
   *
   * `picture()` は描く内容を返す関数で、何もなければ null を返す:
   * - `geometry`, `points`: 曲面の頂点とデータ点
   * - `bounds`: 視野に収める球 `{ center, radius }`
   * - `range`: 距離の色分けの下限と上限
   * - `layers`: 表示する要素の名前（mesh, lines, borders, net, residuals, points）と真偽値
   * - `cut`: 重ねて強調する線。なければ null
   */
  function create(canvas, picture) {
    const gl = canvas.getContext("webgl2", { antialias: true });

    function program(vertex, fragment) {
      const linked = gl.createProgram();
      for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
        const shader = gl.createShader(type);
        gl.shaderSource(shader, "#version 300 es\nprecision highp float;\n" + source);
        gl.compileShader(shader);
        if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
        gl.attachShader(linked, shader);
      }
      gl.linkProgram(linked);
      if (!gl.getProgramParameter(linked, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(linked));
      const uniforms = {};
      for (let i = 0; i < gl.getProgramParameter(linked, gl.ACTIVE_UNIFORMS); i++) {
        const { name } = gl.getActiveUniform(linked, i);
        uniforms[name] = gl.getUniformLocation(linked, name);
      }
      return { linked, uniforms, at: (name) => gl.getAttribLocation(linked, name) };
    }
    const programs = gl && {
      mesh: program(
        `in vec3 position; in vec3 normal; uniform mat4 matrix; out vec3 n;
         void main() { n = normal; gl_Position = matrix * vec4(position, 1.0); }`,
        `in vec3 n; uniform vec3 color; uniform vec3 light; uniform vec3 eye; out vec4 result;
         void main() {
           vec3 m = normalize(n);
           if (dot(m, eye) < 0.0) m = -m;
           float diffuse = max(dot(m, light), 0.0);
           float gloss = pow(max(dot(m, normalize(light + eye)), 0.0), 48.0);
           result = vec4(color * (0.52 + 0.5 * diffuse) + 0.10 * gloss, 1.0);
         }`),
      line: program(
        `in vec2 corner; in vec3 a; in vec3 b; uniform mat4 matrix; uniform vec2 viewport; uniform float width; uniform float bias;
         void main() {
           vec4 p = matrix * vec4(a, 1.0), q = matrix * vec4(b, 1.0);
           vec2 d = (q.xy / q.w - p.xy / p.w) * viewport;
           d = length(d) > 1e-6 ? normalize(d) : vec2(1.0, 0.0);
           vec4 c = mix(p, q, corner.x);
           c.xy += (vec2(-d.y, d.x) * corner.y + d * (corner.x - 0.5)) * width / viewport * c.w;
           c.z -= bias * c.w;
           gl_Position = c;
         }`,
        `uniform vec4 color; out vec4 result; void main() { result = color; }`),
      point: program(
        `in vec3 position; in float value; uniform mat4 matrix; uniform float size; uniform float bias; uniform vec2 range; out float t;
         void main() {
           t = clamp((log(max(value, 1e-12)) - range.x) / (range.y - range.x), 0.0, 1.0);
           gl_Position = matrix * vec4(position, 1.0);
           gl_Position.z -= bias * gl_Position.w;
           gl_PointSize = size;
         }`,
        `in float t; uniform vec3 near; uniform vec3 middle; uniform vec3 far; uniform vec3 ring; uniform float fade; out vec4 result;
         void main() {
           float r = length(gl_PointCoord - 0.5) * 2.0;
           if (r > 1.0) discard;
           vec3 fill = t < 0.5 ? mix(near, middle, t * 2.0) : mix(middle, far, t * 2.0 - 1.0);
           result = vec4(r > 0.74 ? ring : fill, mix(1.0, 0.7 * smoothstep(0.6, 0.9, t), fade));
         }`),
    };
    const buffers = {};
    function upload(name, data, target = gl.ARRAY_BUFFER) {
      buffers[name] ??= gl.createBuffer();
      gl.bindBuffer(target, buffers[name]);
      gl.bufferData(target, data, gl.DYNAMIC_DRAW);
    }
    function attribute(location, name, size, stride = 0, offset = 0, divisor = 0) {
      gl.bindBuffer(gl.ARRAY_BUFFER, buffers[name]);
      gl.enableVertexAttribArray(location);
      gl.vertexAttribPointer(location, size, gl.FLOAT, false, stride, offset);
      gl.vertexAttribDivisor(location, divisor);
    }
    function rgb(name) {
      const hex = css(name).replace("#", "");
      return [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
    }

    const HOME = { azimuth: -60, elevation: 28, zoom: 1 };
    const camera = { ...HOME };
    const dot3 = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

    function viewMatrix(aspect, bounds) {
      const [a, e] = [camera.azimuth * Math.PI / 180, camera.elevation * Math.PI / 180];
      const eye = [Math.cos(e) * Math.cos(a), Math.cos(e) * Math.sin(a), Math.sin(e)];
      const right = [-Math.sin(a), Math.cos(a), 0];
      const up = [-Math.sin(e) * Math.cos(a), -Math.sin(e) * Math.sin(a), Math.cos(e)];
      const { center, radius } = bounds;
      const half = Math.tan(15 * Math.PI / 180);
      const distance = radius * 1.02 / Math.sin(15 * Math.PI / 180) / Math.min(1, aspect) / camera.zoom;
      const [near, far] = [Math.max(distance - radius * 2, distance * 0.02), distance + radius * 2];
      const rows = [right, up, eye].map((axis, i) => [...axis, -dot3(axis, center) - (i === 2 ? distance : 0)]);
      const [sx, sy] = [1 / (half * aspect), 1 / half];
      const [p, q] = [(far + near) / (near - far), 2 * far * near / (near - far)];
      const matrix = new Float32Array(16);
      for (let c = 0; c < 4; c++) {
        matrix[c * 4] = sx * rows[0][c];
        matrix[c * 4 + 1] = sy * rows[1][c];
        matrix[c * 4 + 2] = p * rows[2][c] + (c === 3 ? q : 0);
        matrix[c * 4 + 3] = -rows[2][c];
      }
      const light = [0, 1, 2].map((i) => right[i] * -0.45 + up[i] * 0.75 + eye[i] * 0.9);
      const length = Math.hypot(...light);
      return { matrix, eye, light: light.map((x) => x / length) };
    }

    /** 曲面の裏に隠れた部分だけを、重ねて薄く描く。 */
    function behind(paint) {
      gl.depthFunc(gl.GREATER);
      gl.depthMask(false);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      paint();
      gl.disable(gl.BLEND);
      gl.depthMask(true);
      gl.depthFunc(gl.LESS);
    }
    function drawLines(matrix, ratio, name, segments, color, width, bias, alpha = 1) {
      if (segments.length === 0) return;
      upload(name, segments);
      const { linked, uniforms, at } = programs.line;
      gl.useProgram(linked);
      gl.uniformMatrix4fv(uniforms.matrix, false, matrix);
      gl.uniform2f(uniforms.viewport, canvas.width, canvas.height);
      gl.uniform1f(uniforms.width, width * ratio);
      gl.uniform1f(uniforms.bias, bias);
      gl.uniform4f(uniforms.color, ...rgb(color), alpha);
      attribute(at("corner"), "corner", 2);
      attribute(at("a"), name, 3, 24, 0, 1);
      attribute(at("b"), name, 3, 24, 12, 1);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, segments.length / 6);
    }
    function segments(vertices, pairs) {
      const out = new Float32Array(pairs.length * 3);
      pairs.forEach((index, i) => out.set(vertices.subarray(index * 3, index * 3 + 3), i * 3));
      return out;
    }

    let pending = false;
    function redraw() {
      if (!gl || pending) return;
      pending = true;
      requestAnimationFrame(() => { pending = false; draw(); });
    }
    function draw() {
      if (!gl) return;
      const ratio = Math.min(devicePixelRatio || 1, 2);
      const [width, height] = [canvas.clientWidth, canvas.clientHeight].map((x) => Math.max(1, Math.round(x * ratio)));
      if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
      gl.viewport(0, 0, width, height);
      gl.clearColor(...rgb("--surface-1"), 1);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.enable(gl.DEPTH_TEST);
      const drawn = picture();
      if (!drawn) return;
      const { geometry: g, points, layers: on } = drawn;
      const { matrix, eye, light } = viewMatrix(width / height, drawn.bounds);
      upload("corner", new Float32Array([0, -1, 0, 1, 1, -1, 1, 1]));

      if (on.mesh) {
        const { linked, uniforms, at } = programs.mesh;
        gl.useProgram(linked);
        gl.uniformMatrix4fv(uniforms.matrix, false, matrix);
        gl.uniform3fv(uniforms.color, rgb("--mesh"));
        gl.uniform3fv(uniforms.light, light);
        gl.uniform3fv(uniforms.eye, eye);
        upload("positions", g.positions);
        attribute(at("position"), "positions", 3);
        upload("normals", g.normals);
        attribute(at("normal"), "normals", 3);
        upload("triangles", g.shape.triangles, gl.ELEMENT_ARRAY_BUFFER);
        gl.drawElements(gl.TRIANGLES, g.shape.triangles.length, gl.UNSIGNED_INT, 0);
      }
      const lines = (...rest) => drawLines(matrix, ratio, ...rest);
      if (on.lines) lines("lines", segments(g.positions, g.shape.lines), "--mesh-line", 1, 3e-3);
      if (on.borders) lines("borders", segments(g.positions, g.shape.borders), "--mesh-border", 1.8, 5e-3);
      if (on.net) lines("net", segments(g.net, g.shape.net), "--series-3", 1.4, 5e-3);
      if (drawn.cut) {
        behind(() => lines("cut", drawn.cut, "--series-2", 3, 7e-3, 0.45));
        lines("cut", drawn.cut, "--series-2", 3, 7e-3);
      }
      if (on.residuals) {
        const pairs = new Float32Array(points.length * 2);
        for (let i = 0; i < points.length; i += 3) {
          pairs.set(points.subarray(i, i + 3), i * 2);
          pairs.set(g.feet.subarray(i, i + 3), i * 2 + 3);
        }
        behind(() => lines("residuals", pairs, "--series-2", 1.2, 6e-3, 0.45));
        lines("residuals", pairs, "--series-2", 1.4, 6e-3);
      }
      if (on.points) {
        const { linked, uniforms, at } = programs.point;
        gl.useProgram(linked);
        gl.uniformMatrix4fv(uniforms.matrix, false, matrix);
        gl.uniform1f(uniforms.size, (points.length > 3000 ? 6 : 8) * ratio);
        gl.uniform1f(uniforms.bias, 8e-3);
        gl.uniform2f(uniforms.range, Math.log(drawn.range[0]), Math.log(drawn.range[1]));
        for (const name of ["near", "middle", "far"]) gl.uniform3fv(uniforms[name], rgb("--" + name));
        gl.uniform3fv(uniforms.ring, rgb("--surface-1"));
        upload("points", points);
        attribute(at("position"), "points", 3);
        upload("distances", g.distances);
        attribute(at("value"), "distances", 1);
        const paint = (fade) => { gl.uniform1f(uniforms.fade, fade); gl.drawArrays(gl.POINTS, 0, points.length / 3); };
        behind(() => paint(1));  // 曲面から遠い点ほど、裏にあってもよく見える。
        paint(0);
      }
    }

    function turn(dx, dy) {
      camera.azimuth -= dx;
      camera.elevation = Math.max(-89, Math.min(89, camera.elevation + dy));
      redraw();
    }
    function home() {
      Object.assign(camera, HOME);
      redraw();
    }
    function zoom(factor) {
      camera.zoom = Math.max(0.4, Math.min(12, camera.zoom * factor));
      redraw();
    }
    const touches = new Map();
    canvas.addEventListener("pointerdown", (e) => { canvas.setPointerCapture(e.pointerId); touches.set(e.pointerId, [e.clientX, e.clientY]); });
    canvas.addEventListener("pointermove", (e) => {
      const previous = touches.get(e.pointerId);
      if (!previous) return;
      const spread = () => { const [a, b] = [...touches.values()]; return Math.hypot(a[0] - b[0], a[1] - b[1]); };
      if (touches.size === 1) turn((e.clientX - previous[0]) * 0.4, (e.clientY - previous[1]) * 0.4);
      const before = touches.size === 2 ? spread() : 0;
      touches.set(e.pointerId, [e.clientX, e.clientY]);
      if (before > 0) zoom(spread() / before);
    });
    for (const name of ["pointerup", "pointercancel"]) canvas.addEventListener(name, (e) => touches.delete(e.pointerId));
    canvas.addEventListener("wheel", (e) => { e.preventDefault(); zoom(Math.exp(-e.deltaY * 0.0015)); }, { passive: false });
    canvas.addEventListener("keydown", (e) => {
      const action = {
        ArrowLeft: () => turn(8, 0), ArrowRight: () => turn(-8, 0), ArrowUp: () => turn(0, 8), ArrowDown: () => turn(0, -8),
        "+": () => zoom(1.15), "=": () => zoom(1.15), "-": () => zoom(1 / 1.15), 0: home,
      }[e.key];
      if (action) { e.preventDefault(); action(); }
    });
    new ResizeObserver(redraw).observe(canvas);
    matchMedia("(prefers-color-scheme: dark)").addEventListener("change", redraw);

    return { supported: Boolean(gl), draw, redraw, home };
  }

  return { create };
})();
