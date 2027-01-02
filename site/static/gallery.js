const filters = document.querySelector('.gallery-filters');
const query = document.querySelector('#gallery-query');
const level = document.querySelector('#gallery-level');
const topic = document.querySelector('#gallery-topic');
const count = document.querySelector('#gallery-count');
const cards = [...document.querySelectorAll('#gallery .example-card')];

function update() {
  const terms = query.value.toLowerCase().trim().split(/\s+/);
  let visible = 0;
  for (const card of cards) {
    const text = card.textContent.toLowerCase();
    card.hidden = !terms.every(term => text.includes(term)) ||
      (level.value !== '' && level.value !== card.dataset.level) ||
      (topic.value !== '' && topic.value !== card.dataset.topic);
    if (!card.hidden) visible++;
  }
  count.textContent = visible ? visible + ' of ' + cards.length + ' examples' : 'No examples match. Try a broader search.';
}

filters.hidden = false;
filters.addEventListener('input', update);
update();
