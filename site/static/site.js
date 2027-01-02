const root = document.documentElement;
const base = root.dataset.base;
const theme = document.querySelector('.theme');
const systemTheme = matchMedia('(prefers-color-scheme: dark)');

function updateThemeLabel() {
  const dark = root.dataset.theme === 'dark' || (!root.dataset.theme && systemTheme.matches);
  theme.setAttribute('aria-label', dark ? 'Use light theme' : 'Use dark theme');
}

theme.hidden = false;
updateThemeLabel();
systemTheme.addEventListener('change', updateThemeLabel);
theme.addEventListener('click', () => {
  const next = theme.getAttribute('aria-label') === 'Use dark theme' ? 'dark' : 'light';
  root.dataset.theme = next;
  updateThemeLabel();
  try { localStorage.setItem('geomera-theme', next); } catch { /* Optional preference storage. */ }
});

export async function copyText(button, value) {
  try {
    await navigator.clipboard.writeText(value);
    button.textContent = 'Copied';
  } catch {
    button.textContent = 'Clipboard unavailable';
  }
  clearTimeout(button.copyTimer);
  button.copyTimer = setTimeout(() => { button.textContent = button.dataset.label; }, 1800);
}

for (const button of document.querySelectorAll('.copy')) {
  button.hidden = false;
  button.dataset.label = button.textContent;
  button.addEventListener('click', () => copyText(button, button.closest('.codebox').querySelector('code').textContent));
}

let indexPromise;
function searchIndex() {
  indexPromise ??= fetch(base + 'assets/search.json').then(response => {
    if (!response.ok) throw new Error('Search index unavailable');
    return response.json();
  }).catch(error => {
    indexPromise = undefined;
    throw error;
  });
  return indexPromise;
}

function installSearch(container) {
  container.innerHTML = '<label for="' + (container.closest('dialog') ? 'dialog-query' : 'page-query') +
    '">Search documentation and examples</label><input type="search" placeholder="Try tangent, dimensions, or SVG">' +
    '<p role="status" class="search-status"></p><ol class="search-results"></ol>';
  const input = container.querySelector('input');
  input.id = container.querySelector('label').htmlFor;
  const status = container.querySelector('[role=status]');
  const results = container.querySelector('ol');
  let revision = 0;

  async function search() {
    const query = input.value.toLowerCase().trim();
    const terms = query.split(/\s+/).filter(Boolean);
    const current = ++revision;
    results.replaceChildren();
    if (!terms.length) { status.textContent = 'Search by keyword or sketch name.'; return; }
    status.textContent = 'Searching…';
    try {
      const entries = await searchIndex();
      if (current !== revision) return;
      const matches = [];
      for (const [url, title, heading, edition, body] of entries) {
        const name = [title, heading, edition].join(' ').toLowerCase();
        const text = body.toLowerCase();
        if (!terms.every(term => name.includes(term) || text.includes(term))) continue;
        const score = (name.includes(query) ? 20 : 0) +
          terms.reduce((sum, term) => sum + (name.includes(term) ? 5 : 1), 0);
        const offset = Math.max(0, text.indexOf(terms[0]) - 32);
        matches.push({ url, title, heading, edition, snippet: (offset ? '…' : '') + body.slice(offset, offset + 135), score });
      }
      matches.sort((a, b) => b.score - a.score);
      status.textContent = matches.length > 24 ? 'Showing 24 of ' + matches.length + ' matching sections.' :
        matches.length + (matches.length === 1 ? ' matching section.' : ' matching sections.');
      for (const { url, title, heading, edition, snippet } of matches.slice(0, 24)) {
        const item = document.createElement('li');
        const link = document.createElement('a');
        const preview = document.createElement('p');
        link.href = base + url;
        link.textContent = heading ? title + ' / ' + heading : title;
        if (edition) {
          const label = document.createElement('span');
          label.className = 'search-edition';
          label.textContent = edition;
          link.append(' ', label);
        }
        preview.textContent = snippet;
        item.append(link, preview);
        results.append(item);
      }
    } catch {
      if (current === revision) status.textContent = 'Search is temporarily unavailable.';
    }
  }

  input.addEventListener('input', search);
  return { input, search };
}

const dialog = document.querySelector('#search-dialog');
const dialogSearch = installSearch(dialog.querySelector('[data-search-ui]'));
const searchLink = document.querySelector('[data-search]');
function openSearch() {
  if (!dialog.open) dialog.showModal();
  dialogSearch.input.focus();
}
searchLink.addEventListener('click', event => { event.preventDefault(); openSearch(); });
document.addEventListener('keydown', event => {
  const editing = event.target.closest?.('input, textarea, select, [contenteditable]');
  if (((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') ||
      (!editing && !event.altKey && !event.metaKey && !event.ctrlKey && event.key === '/')) {
    event.preventDefault();
    openSearch();
  }
});
dialog.addEventListener('click', event => {
  if (event.target === dialog) dialog.close();
  if (event.target.closest('.search-results a')) dialog.close();
});
dialog.addEventListener('keydown', event => {
  if (event.key === 'Escape') {
    event.preventDefault();
    dialog.close();
  }
});
dialog.addEventListener('close', () => searchLink.focus());
const onPage = document.querySelector('main [data-search-ui]');
if (onPage) {
  const { input, search } = installSearch(onPage);
  input.value = new URLSearchParams(location.search).get('q') ?? '';
  search();
}
