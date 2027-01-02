/** Compare the browser engine's contract with the native CLI. */
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';

const [wasm, cli] = process.argv.slice(2);
if (!wasm || !cli) throw new Error('Usage: node site/check-wasm.mjs WASM NATIVE_CLI');

const { instance } = await WebAssembly.instantiate(readFileSync(wasm));
const api = instance.exports;
const encoder = new TextEncoder();
const decoder = new TextDecoder();

function web(source, branch = 0) {
  const bytes = encoder.encode(source);
  new Uint8Array(api.memory.buffer, api.source_pointer(), bytes.length).set(bytes);
  const length = api.solve_source(bytes.length, branch);
  return JSON.parse(decoder.decode(new Uint8Array(api.memory.buffer, api.output_pointer(), length)));
}

function svgOutline(svg) {
  const tags = [...svg.matchAll(/<(line|circle|path|polyline|polygon|text)\b/g)].map(match => match[1]);
  return { tags, title: svg.match(/<title>(.*?)<\/title>/)?.[1], labels: svg.match(/<desc>(.*?)<\/desc>/)?.[1] };
}

let branches = 0;
const examples = readdirSync('examples').filter(name => name.endsWith('.geom')).sort();
for (const name of examples) {
  const source = readFileSync('examples/' + name, 'utf8');
  const native = JSON.parse(execFileSync(cli, ['solve', '-', '--json'], { input: source, encoding: 'utf8' })).report;
  const browser = web(source);
  assert.equal(browser.status, native.status, name + ' status');
  assert.equal(browser.degrees, native.degrees_of_freedom, name + ' degrees of freedom');
  assert.equal(browser.branches, 1 + native.alternatives.length, name + ' sampled branches');
  branches += browser.branches;
  for (let branch = 0; branch < browser.branches; branch++) {
    const svg = execFileSync(cli, ['export', '-', '--format', 'svg', '--branch', String(branch)], {
      input: source, encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe']
    });
    const drawing = branch === 0 ? browser.svg : web(source, branch).svg;
    assert.deepEqual(svgOutline(drawing), svgOutline(svg), name + ' branch ' + branch + ' SVG elements and dimension labels');
  }
  assert.equal(browser.highlights.map(row => row.map(part => part[1]).join('')).join('\n'), source);
}

for (const name of ['conflict', 'unresolved']) {
  const source = readFileSync('site/sketches/learn/' + name + '.geom', 'utf8');
  const result = spawnSync(cli, ['solve', '-', '--json'], { input: source, encoding: 'utf8' });
  assert.equal(result.status, 4);
  const native = JSON.parse(result.stdout).report;
  const browser = web(source);
  assert.equal(browser.status, native.status);
  assert.deepEqual(browser.diagnostics, native.diagnostics);
}
const plate = readFileSync('examples/parametric-plate.geom', 'utf8');
const wider = plate.replace('width = 8 cm', 'width = 10 cm');
assert.equal(web(wider).degrees, 0);
assert.deepEqual(svgOutline(web(wider).svg), svgOutline(execFileSync(cli, ['export', '-', '--format', 'svg'], {
  input: wider, encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe']
})));
assert.match(web(wider).svg, /100 mm/);
assert.equal(web(plate.replace('grid margin / 2', 'grid 5 deg')).diagnostics[0].line, 3);

const linkage = readFileSync('examples/linkage-branches.geom', 'utf8');
assert.notEqual(web(linkage, 0).svg, web(linkage, 1).svg);
assert.equal(web('sketch broken\n    bad declaration').diagnostics[0].line, 2);
assert.equal(web(linkage + '# ✓').highlights.at(-1).at(-2)[1], '# ✓');
const oversize = api.solve_source(65537, 0);
assert.equal(JSON.parse(decoder.decode(new Uint8Array(api.memory.buffer, api.output_pointer(), oversize))).status, 'limit');
console.log(`Compared native and WebAssembly results for ${examples.length} examples and ${branches} sampled branches.`);
