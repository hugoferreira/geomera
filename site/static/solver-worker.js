const MAX_SOURCE = 64 * 1024;
const encoder = new TextEncoder();
const decoder = new TextDecoder();
let engine;

async function start() {
  const response = await fetch(new URL('./geomera_web.wasm', import.meta.url));
  if (!response.ok) throw new Error('The WebAssembly file is unavailable.');
  return (await WebAssembly.instantiate(await response.arrayBuffer())).instance.exports;
}

self.onmessage = async ({ data: { id, source, branch } }) => {
  try {
    const bytes = encoder.encode(source);
    if (bytes.length > MAX_SOURCE) {
      self.postMessage({ id, status: 'limit', diagnostics: [{ message: 'Sketch source exceeds 64 KiB.' }] });
      return;
    }
    const { memory, source_pointer, output_pointer, solve_source } = await (engine ??= start());
    self.postMessage({ id, ready: true });
    new Uint8Array(memory.buffer, source_pointer(), bytes.length).set(bytes);
    const length = solve_source(bytes.length, branch);
    const response = decoder.decode(new Uint8Array(memory.buffer, output_pointer(), length));
    self.postMessage({ ...JSON.parse(response), id });
  } catch {
    self.postMessage({ id, status: 'unavailable', diagnostics: [{ message: 'The browser solver could not run. Try the native CLI or reload the page.' }] });
  }
};
