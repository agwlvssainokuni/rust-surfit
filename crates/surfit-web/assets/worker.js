// 計算を受け持つ Web Worker。wasm の呼び出し方は、このクレートの src/lib.rs の約束に従う。
"use strict";
let module = null;
const read = (memory, at, length) => new TextDecoder().decode(new Uint8Array(memory.buffer, at, length));

async function call(text) {
  let response = null, trouble = "";
  // 要求ごとに作り直す。前の計算で広げたメモリーは返され、異常終了の影響も残らない。
  const { exports } = await WebAssembly.instantiate(await module, { surfit: {
    now: () => performance.now(),
    respond: (at, length) => { response = read(exports.memory, at, length); },
    report: (at, length) => { trouble = read(exports.memory, at, length); },
  } });
  const request = new TextEncoder().encode(text);
  try {
    const at = exports.allocate(request.length);
    new Uint8Array(exports.memory.buffer, at, request.length).set(request);
    exports.handle(at, request.length);
  } catch (error) {
    console.error(trouble || error);
    throw new Error("計算を続けられませんでした（" + (trouble ? "内部エラー" : "メモリー不足") + "）。点かパッチを減らしてみてください");
  }
  return response;
}
onmessage = async ({ data }) => {
  if (data.wasm) { module = WebAssembly.compile(data.wasm); return; }
  try {
    postMessage({ response: await call(data.request) });
  } catch (error) {
    postMessage({ failure: error.message });
  }
};
