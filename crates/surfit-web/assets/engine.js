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
/** 計算の依頼。wasm を Web Worker で動かし、その間も画面が固まらないようにする。 */
const Engine = (() => {
  const { $ } = Dom;
  const wasm = Uint8Array.from(atob($("wasm").textContent), (c) => c.charCodeAt(0));
  const source = URL.createObjectURL(new Blob([$("worker").textContent], { type: "text/javascript" }));
  let worker = null, waiting = null;

  function start() {
    worker = new Worker(source);
    worker.onmessage = ({ data }) => {
      const { resolve, reject } = waiting;
      waiting = null;
      if (data.failure) reject(new Error(data.failure));
      else resolve(data.response);
    };
    worker.onerror = (event) => {
      event.preventDefault();
      waiting?.reject(new Error("計算を始められません: " + event.message));
      waiting = null;
    };
    worker.postMessage({ wasm });
  }
  /** 要求を送り、応答を待つ。失敗は、画面に出せる説明を持つ Error にする。 */
  async function ask(request) {
    if (!worker) start();
    const text = await new Promise((resolve, reject) => {
      waiting = { resolve, reject };
      worker.postMessage({ request: JSON.stringify(request) });
    });
    const response = JSON.parse(text);
    if (response.error !== undefined) throw new Error(response.error);
    return response;
  }
  /** 計算は途中で止められないので、Worker ごと捨てる。 */
  function cancel() {
    worker?.terminate();
    worker = null;
    waiting?.reject(new Error("中止しました"));
    waiting = null;
  }

  return { ask, cancel, get busy() { return waiting !== null; } };
})();
