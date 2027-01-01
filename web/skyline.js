// 하늘 보기의 시간 막대: 바탕은 하늘의 밝기(낮·박명·밤), 선은 해와 달의 높이
import { hhmm, svg } from './format.js';

const TINT = [[-18, [16, 22, 48]], [-12, [24, 36, 78]], [-6, [58, 76, 134]], [-1, [214, 142, 104]], [4, [240, 206, 150]], [12, [176, 211, 240]], [30, [150, 197, 238]]];
function tint(alt) {
  if (alt <= TINT[0][0]) return TINT[0][1];
  for (let i = 1; i < TINT.length; i++) {
    const [b, c] = TINT[i], [a, d] = TINT[i - 1];
    if (alt <= b) return c.map((v, k) => Math.round(d[k] + ((v - d[k]) * (alt - a)) / (b - a)));
  }
  return TINT.at(-1)[1];
}

export function drawSkyBar(el, info, minute, marks) {
  const w = el.clientWidth, hgt = el.clientHeight;
  if (!w || !info) return;
  const { from, to } = info, bar = hgt - 20, base = bar - 7;
  const x = (m) => ((m - from) / (to - from)) * w;
  const y = (a) => base - (Math.max(a, -8) / 90) * (base - 4);
  const step = (to - from) / 144;
  const at = (c, m) => { const i = Math.min(143.99, Math.max(0, (m - from) / step)), k = Math.floor(i); return c[k] + (c[k + 1] - c[k]) * (i - k); };
  const line = (c) => c.map((a, i) => `${i ? 'L' : 'M'}${x(from + i * step).toFixed(1)} ${y(a).toFixed(1)}`).join('');
  const grad = svg('linearGradient', { id: 'sky-grad' });
  for (let i = 0; i <= 144; i += 4) grad.append(svg('stop', { offset: i / 144, 'stop-color': `rgb(${tint(info.sun[i])})` }));
  const clip = svg('clipPath', { id: 'sky-clip' }, svg('rect', { x: 0, y: 0, width: w, height: bar, rx: 9 }));
  const px = Math.min(w - 1, Math.max(1, x(minute)));
  const up = (c) => at(c, minute) > -1;
  const g = svg('g', { 'clip-path': 'url(#sky-clip)' },
    svg('rect', { class: 'plain', width: w, height: bar, fill: 'url(#sky-grad)' }),
    svg('path', { class: 'moon-line', d: line(info.moon) }), svg('path', { class: 'sun-line', d: line(info.sun) }),
    svg('rect', { class: 'soil', x: 0, y: base, width: w, height: bar - base }),
    ...marks.map((m) => svg('line', { class: 'mark', x1: x(m.minute), x2: x(m.minute), y1: 0, y2: bar })),
    svg('line', { class: 'hand', x1: px, x2: px, y1: 0, y2: bar }));
  if (up(info.moon)) g.append(svg('circle', { class: 'moon-orb', cx: px, cy: y(at(info.moon, minute)), r: 5.5 }));
  if (up(info.sun)) g.append(svg('circle', { class: 'sun-orb', cx: px, cy: y(at(info.sun, minute)), r: 7 }));
  // 글자가 겹치면 먼저 온 것만 남긴다
  const used = [], texts = [];
  for (const m of marks) {
    const t = m.time === false ? m.name : `${m.name} ${hhmm(((m.minute % 1440) + 1440) % 1440)}`, half = t.length * 3.9 + 4;
    const c = Math.min(w - half, Math.max(half, x(m.minute)));
    if (used.some(([a, b]) => c - half < b && c + half > a)) continue;
    used.push([c - half, c + half]);
    texts.push(svg('text', { x: c, y: hgt - 4, 'text-anchor': 'middle' }, t));
  }
  el.replaceChildren(svg('defs', {}, grad, clip), g, ...texts);
}
