// Fictional active minutes for one day, week and month.
const categories = [
  ['Работа', '#238765'], ['Обучение', '#8ebcf2'],
  ['Общение', '#f4bb63'], ['Отдых', '#b7a0e8']
];
const sources = [
  ['VS Code', 0, 132, 685, 2930, '<path fill="#007acc" d="M1 7l3-2 17 13v5z"/><path fill="#168ada" d="M1 17L19 1l4 2L4 19z"/><path fill="#36a9f4" d="M16 4l4-3 3 2v18l-3 2-4-3z"/>'],
  ['Figma', 0, 64, 573, 2180, '<path fill="#f24e1e" d="M12 0H8a4 4 0 000 8h4z"/><path fill="#ff7262" d="M12 0h4a4 4 0 010 8h-4z"/><path fill="#a259ff" d="M12 8H8a4 4 0 000 8h4z"/><circle fill="#1abcfe" cx="16" cy="12" r="4"/><path fill="#0acf83" d="M12 16H8a4 4 0 104 4z"/>'],
  ['youtube.com', 1, 84, 321, 1772, '<rect y="4" width="24" height="16" fill="#f00" rx="5"/><path d="M10 8v8l6-4" fill="white"/>'],
  ['Telegram', 2, 60, 377, 1395, '<circle cx="12" cy="12" r="12" fill="#29a9e8"/><path fill="white" d="M5 11l13-5-2 12-6-4 5-5-7 4-4-1z"/>'],
  ['Музыка', 3, 44, 192, 1060, '<circle cx="12" cy="12" r="12" fill="#9763d4"/><path fill="white" d="M10 6v8a3 3 0 102 3V9l5-1V5z"/>']
];
const $ = selector => document.querySelector(selector);
const periods = [...document.querySelectorAll('.period button')];
const time = minutes => minutes >= 60
  ? Math.floor(minutes / 60) + 'ч' + (minutes % 60 ? ' ' + minutes % 60 + 'м' : '')
  : minutes + 'м';
let period = 0;
let filter = null;

const slices = categories.map(([name, color], index) => {
  const ring = document.createElementNS('http://www.w3.org/2000/svg', 'circle');
  for (const [key, value] of Object.entries({cx:100,cy:100,r:88,pathLength:100,stroke:color})) {
    ring.setAttribute(key, value);
  }
  $('.dial svg').append(ring);
  const key = document.createElement('button');
  key.className = 'key';
  key.innerHTML = '<i style="--color:' + color + '"></i>' + name + '<b></b>';
  key.onclick = () => {
    filter = filter === index ? null : index;
    render();
  };
  $('#legend').append(key);
  return {ring, key};
});

function render() {
  const minutes = source => source[2 + period];
  const totals = categories.map((_, i) => sources.reduce((sum, s) =>
    sum + (s[1] === i ? minutes(s) : 0), 0));
  const total = totals.reduce((a,b) => a+b);
  $('#total').textContent = time(filter === null ? total : totals[filter]);
  $('#label').textContent = filter === null
    ? ['За сегодня','За неделю','За месяц'][period] : categories[filter][0];
  let offset = 0;
  slices.forEach(({ring, key}, i) => {
    const share = totals[i] / total * 100;
    ring.setAttribute('stroke-dasharray', (share - .65) + ' 100');
    ring.setAttribute('stroke-dashoffset', -offset);
    ring.style.opacity = filter === null || filter === i ? 1 : .22;
    key.lastChild.textContent = time(totals[i]);
    key.setAttribute('aria-pressed', filter === i);
    offset += share;
  });
  const rows = sources.filter(s => filter === null || s[1] === filter)
    .sort((a,b) => minutes(b) - minutes(a)).slice(0,3);
  $('#apps').innerHTML = rows.map(s => `
    <div class="app"><svg aria-hidden="true" viewBox="0 0 24 24">${s[5]}</svg>
    <span>${s[0]}</span><i style="--size:${minutes(s)/minutes(rows[0])*100}%;--color:${categories[s[1]][1]}"></i>
    <b>${time(minutes(s))}</b></div>`).join('');
  $('#reset').hidden = filter === null;
  periods.forEach((button, i) => button.setAttribute('aria-pressed', period === i));
}
periods.forEach((button,i) => button.onclick = () => {
  period = i;
  render();
});
$('#reset').onclick = () => {
  slices[filter].key.focus();
  filter = null;
  render();
};
render();
