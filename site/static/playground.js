import { copyText } from './site.js';

const base = document.documentElement.dataset.base;
const source = document.querySelector('#source');
const colors = document.querySelector('#source-colors');
const panel = source.closest('.play-source');
const figure = document.querySelector('#play-drawing');
const placeholder = document.querySelector('#no-drawing');
const examples = document.querySelector('#play-example');
const branch = document.querySelector('#play-branch');
const diagnostics = document.querySelector('#play-diagnostics');
const status = document.querySelector('#play-status');
const share = document.querySelector('#share-sketch');
const copy = document.querySelector('#copy-sketch');
const downloadSource = document.querySelector('#download-source');
const downloadDrawing = document.querySelector('#download-drawing');
const reset = document.querySelector('#reset-sketch');
const parameter = document.querySelector('#play-width');
const parameterRow = parameter.closest('label');
const showEmpty = 'Edit or choose a sketch to solve it on this device.';
const defaultExample = 'parametric-bracket';
const statuses = {
  solved: 'Solved', underdetermined: 'Underdetermined', unresolved: 'Unresolved',
  inconsistent: 'Conflicting constraints', invalid: 'Invalid source', unavailable: 'Solver unavailable',
  timeout: 'Solve timed out', limit: 'Size limit',
};
let worker;
let job = 0;
let loading = 0;
let solving;
let debounce;
let watchdog;
let original = '';
let drawingUrl;
let clipTimer;

function flash(button, label) {
  button.textContent = label;
  clearTimeout(clipTimer);
  clipTimer = setTimeout(() => { button.textContent = button.dataset.label; }, 1800);
}

function showDiagnostics(items) {
  diagnostics.replaceChildren();
  for (const { line, code, message } of items) {
    const item = document.createElement('li');
    if (line) {
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = 'Line ' + line;
      button.addEventListener('click', () => {
        const lines = source.value.split('\n');
        const start = lines.slice(0, line - 1).reduce((sum, text) => sum + text.length + 1, 0);
        source.focus();
        source.setSelectionRange(start, start + (lines[line - 1]?.length ?? 0));
      });
      item.append(button);
    }
    const text = document.createElement('span');
    text.textContent = (code ? code + ' · ' : '') + message;
    item.append(text);
    diagnostics.append(item);
  }
  diagnostics.hidden = diagnostics.children.length === 0;
}

function highlight(rows) {
  if (!rows) return;
  const fragment = document.createDocumentFragment();
  for (const [index, parts] of rows.entries()) {
    if (index) fragment.append('\n');
    for (const [kind, value] of parts) {
      if (kind) {
        const span = document.createElement('span');
        span.className = 'tok-' + kind;
        span.textContent = value;
        fragment.append(span);
      } else {
        fragment.append(value);
      }
    }
  }
  colors.replaceChildren(fragment);
  panel.classList.add('highlighted');
  syncScroll();
}

function syncScroll() {
  colors.scrollTop = source.scrollTop;
  colors.scrollLeft = source.scrollLeft;
}

function draw(svg) {
  if (drawingUrl) URL.revokeObjectURL(drawingUrl);
  drawingUrl = svg ? URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' })) : undefined;
  figure.hidden = !drawingUrl;
  placeholder.hidden = !!drawingUrl;
  if (drawingUrl) {
    figure.alt = 'Solved drawing of the current sketch';
    figure.src = drawingUrl;
  } else {
    figure.removeAttribute('src');
    placeholder.textContent = 'No feasible drawing for the current sketch.';
  }
  downloadDrawing.disabled = !drawingUrl;
}

function showResult(result) {
  const count = result.branches ?? 0;
  const previous = branch.value;
  branch.replaceChildren(...Array.from({ length: count }, (_, n) =>
    new Option(n === 0 ? '0 · Preferred' : n + ' · Alternative', String(n))));
  branch.value = Number(previous) < count ? previous || '0' : count ? '0' : '';
  branch.disabled = count < 2;
  highlight(result.highlights);
  draw(result.svg);
  const freedom = typeof result.degrees === 'number' ? ' · ' + result.degrees + ' local degrees of freedom' : '';
  status.textContent = (statuses[result.status] ?? result.status) + freedom +
    (count > 1 ? ' · ' + count + ' sampled branches' : '');
  showDiagnostics(result.diagnostics ?? []);
}

function cancelWorker() {
  worker?.terminate();
  worker = undefined;
  clearTimeout(watchdog);
  solving = undefined;
}

function deadline(seconds, message) {
  clearTimeout(watchdog);
  watchdog = setTimeout(() => {
    cancelWorker();
    showResult({ status: 'timeout', diagnostics: [{ message }] });
  }, seconds * 1000);
}

function solve() {
  clearTimeout(debounce);
  if (solving !== undefined) cancelWorker();
  const id = ++job;
  solving = id;
  status.textContent = worker ? 'Solving…' : 'Loading local solver…';
  downloadDrawing.disabled = true;
  showDiagnostics([]);
  try {
    if (!worker) {
      worker = new Worker(new URL('./solver-worker.js', import.meta.url), { type: 'module' });
      worker.onmessage = ({ data }) => {
        if (data.id !== job) return;
        if (data.ready) {
          status.textContent = 'Solving…';
          deadline(4, 'The browser stopped this solve after four seconds.');
          return;
        }
        clearTimeout(watchdog);
        solving = undefined;
        showResult(data);
      };
      worker.onerror = () => {
        cancelWorker();
        showResult({ status: 'unavailable', diagnostics: [{ message: 'The solver worker could not start.' }] });
      };
    }
    worker.postMessage({ id, source: source.value, branch: Number(branch.value) });
    deadline(20, 'The browser could not load the solver within twenty seconds. Check your connection and try again.');
  } catch {
    cancelWorker();
    showResult({ status: 'unavailable', diagnostics: [{ message: 'Web workers are unavailable in this browser.' }] });
  }
}

function updateParameter() {
  const match = source.value.match(/^    param width = ([\d.]+) cm[ \t]*$/m);
  parameterRow.hidden = examples.value !== defaultExample || !match;
  if (!parameterRow.hidden) parameter.value = match[1];
}

function changed(immediate = false) {
  panel.classList.remove('highlighted');
  colors.replaceChildren();
  cancelWorkerIfBusy();
  status.textContent = 'Waiting to solve…';
  branch.disabled = true;
  downloadDrawing.disabled = true;
  if (!figure.hidden) figure.alt = 'Previous solved drawing. The current edit is waiting to solve.';
  updateParameter();
  clearTimeout(debounce);
  if (immediate) solve();
  else debounce = setTimeout(solve, 225);
}

function cancelWorkerIfBusy() {
  if (solving !== undefined) {
    job++;
    cancelWorker();
  }
}

function selectedExample() {
  const wanted = new URLSearchParams(location.search).get('example');
  return [...examples.options].some(option => option.value === wanted) ? wanted : defaultExample;
}

async function loadExample(name, shared = null) {
  const request = ++loading;
  clearTimeout(debounce);
  cancelWorkerIfBusy();
  source.disabled = true;
  reset.disabled = true;
  downloadDrawing.disabled = true;
  status.textContent = 'Loading example…';
  placeholder.textContent = showEmpty;
  try {
    const response = await fetch(base + 'sources/' + name + '.geom');
    if (!response.ok) throw new Error();
    const text = await response.text();
    if (request !== loading) return;
    original = text;
    source.value = shared ?? original;
    branch.value = '0';
    changed(true);
  } catch {
    if (request !== loading) return;
    original = '';
    source.value = shared ?? '';
    if (shared) changed(true);
    else status.textContent = 'Example unavailable. Paste a sketch to solve it.';
  } finally {
    if (request === loading) {
      source.disabled = false;
      reset.disabled = false;
    }
  }
}

function loadFromUrl() {
  const name = selectedExample();
  const shared = new URLSearchParams(location.hash.slice(1)).get('sketch');
  examples.value = name;
  loadExample(name, shared && new TextEncoder().encode(shared).length <= 12 * 1024 ? shared : null);
}

function download(url, suffix) {
  const link = document.createElement('a');
  const name = source.value.match(/^sketch\s+([A-Za-z_][A-Za-z_0-9]*)/m)?.[1] ?? 'sketch';
  link.download = name + suffix;
  link.href = url;
  link.click();
}

source.disabled = false;
source.addEventListener('input', () => { branch.value = '0'; changed(); });
source.addEventListener('scroll', syncScroll);
const run = document.querySelector('#run-sketch');
run.disabled = false;
run.addEventListener('click', solve);
source.addEventListener('keydown', event => {
  if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') { event.preventDefault(); solve(); }
});
branch.addEventListener('change', solve);
examples.addEventListener('change', () => {
  const change = new URL(location.href);
  change.searchParams.set('example', examples.value);
  change.hash = '';
  history.pushState(null, '', change);
  loadFromUrl();
});
addEventListener('popstate', loadFromUrl);
parameter.addEventListener('input', () => {
  if (!Number.isFinite(parameter.valueAsNumber) || parameter.valueAsNumber <= 0) return;
  source.value = source.value.replace(/^(    param width = )[\d.]+( cm)/m, (_, before, after) => before + parameter.value + after);
  changed();
});
reset.addEventListener('click', () => {
  source.value = original;
  if (location.hash) history.replaceState(null, '', location.pathname + location.search);
  branch.value = '0';
  changed(true);
  source.focus();
});
copy.addEventListener('click', () => copyText(copy, source.value));
share.addEventListener('click', () => {
  if (new TextEncoder().encode(source.value).length > 12 * 1024) {
    flash(share, 'Sketch too large for a link');
    return;
  }
  const url = new URL(location.href);
  url.hash = new URLSearchParams({ sketch: source.value }).toString();
  history.replaceState(null, '', url);
  copyText(share, url.href);
});
downloadSource.addEventListener('click', () => {
  const url = URL.createObjectURL(new Blob([source.value], { type: 'text/plain' }));
  download(url, '.geom');
  setTimeout(() => URL.revokeObjectURL(url), 1000);
});
downloadDrawing.addEventListener('click', () => { if (drawingUrl) download(drawingUrl, '.svg'); });

loadFromUrl();
