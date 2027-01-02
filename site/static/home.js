const input = document.querySelector('#demo-width');
const image = document.querySelector('#demo-drawing');
const output = document.querySelector('#demo-value');
const sourceWidth = document.querySelector('#demo-source-width');
const labels = document.querySelectorAll('.demo-dimensions strong');
const base = document.documentElement.dataset.base;

try {
  const response = await fetch(base + 'demo/bracket.json');
  if (!response.ok) throw new Error('Demonstration data unavailable');
  const variants = await response.json();
  document.querySelector('.range').hidden = false;
  function showWidth() {
    const variant = variants[(Number(input.value) - Number(input.min)) / Number(input.step)];
    const [width, depth, bore] = variant.dimensions;
    input.setAttribute('aria-valuetext', variant.width + ' centimeters');
    output.value = variant.width + ' cm';
    sourceWidth.textContent = variant.width;
    image.src = variant.drawing;
    image.alt = 'Bracket with width ' + width + ', depth ' + depth + ', and bore ' + bore;
    labels.forEach((label, index) => { label.textContent = variant.dimensions[index]; });
  }
  input.addEventListener('input', showWidth);
  showWidth();
} catch {
  // The initial solved drawing and its source remain visible.
}
