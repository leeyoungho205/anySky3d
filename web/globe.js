// 천구 그림: 지평선, 기운 회전축, 고른 별이 하루에 도는 길
import { svg } from './format.js';

const W = 264, H = 186, CX = 132, CY = 94, R = 74, D = Math.PI / 180;
// 동쪽 조금 위에서 들여다본다. 왼쪽이 남, 오른쪽이 북
const AZ = 72 * D, UP = 15 * D;
const put = ([e, n, u]) => [
  CX + R * (-Math.cos(AZ) * e + Math.sin(AZ) * n),
  CY - R * (-Math.sin(UP) * Math.sin(AZ) * e - Math.sin(UP) * Math.cos(AZ) * n + Math.cos(UP) * u),
];
/** 시간각과 적위(°) → 동, 북, 위 */
export function local(hour, dec, lat) {
  const [h, d, p] = [hour * D, dec * D, lat * D];
  return [-Math.cos(d) * Math.sin(h), Math.cos(p) * Math.sin(d) - Math.sin(p) * Math.cos(d) * Math.cos(h), Math.sin(p) * Math.sin(d) + Math.cos(p) * Math.cos(d) * Math.cos(h)];
}
const path = (pts) => pts.map((p, i) => `${i ? 'L' : 'M'}${put(p).map((v) => v.toFixed(1)).join(' ')}`).join('');
/** 원을 지평선 위와 아래로 나눈다 */
function rounds(lat, dec) {
  const up = [], down = [];
  let run = null, was = null;
  for (let h = 0; h <= 360; h += 3) {
    const p = local(h, dec, lat), over = p[2] >= 0;
    if (over !== was) { if (run) run.push(p); run = [p]; (over ? up : down).push(run); was = over; } else run.push(p);
  }
  return [up.map(path).join(''), down.map(path).join('')];
}

/** star: { dec, hour } 또는 null. 돌려주는 turn(hour)로 별만 옮긴다 */
export function globe(lat, star, name) {
  const pole = local(0, 90, lat), ring = [], arc = [];
  for (let a = 0; a <= 360; a += 6) ring.push([Math.sin(a * D), Math.cos(a * D), 0]);
  for (let a = 0; a <= lat; a += 2) arc.push([0, Math.cos(a * D) * 0.42, Math.sin(a * D) * 0.42]);
  const el = svg('svg', { class: 'globe', viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': `천구 그림: 회전축이 북쪽 지평선에서 ${lat.toFixed(1)}도 기울어 있다` });
  const text = (p, t, dx = 0, dy = 4, cls = '') => { const [x, y] = put(p); return svg('text', { x: x + dx, y: y + dy, 'text-anchor': 'middle', class: cls }, t); };
  const line = (cls, d) => svg('path', { class: cls, d });
  const [eqUp, eqDown] = rounds(lat, 0);
  el.append(
    svg('circle', { class: 'ball', cx: CX, cy: CY, r: R }),
    line('under', eqDown), line('ground', `${path(ring)}Z`),
    line('axis', path([pole.map((v) => -v), pole])), line('equator', eqUp), line('lat', path(arc)),
    text([-0.02, 0.62, 0.17], `${Math.round(lat)}°`, 6, 4, 'mute'),
    text([0, -1, 0], '남', -11), text([0, 1, 0], '북', 11), text([1, 0, 0], '동', 0, 15), text([-1, 0, 0], '서', 0, -6),
    text(pole, '북극성', 12, -7), text(local(0, 0, lat), '적도', -18, -4, 'mute'),
  );
  const [px, py] = put(pole);
  el.append(svg('circle', { class: 'pole', cx: px, cy: py, r: 3 }), svg('circle', { class: 'me', cx: CX, cy: CY, r: 2.6 }));
  if (!star) return { el, turn() {} };
  const [up, down] = rounds(lat, star.dec), dot = svg('circle', { class: 'dot', r: 5 });
  el.append(line('way under', down), line('way', up), dot);
  el.setAttribute('aria-label', `${el.getAttribute('aria-label')}. 노란 원은 ${name}의 하루 길`);
  const turn = (hour) => {
    const p = local(hour, star.dec, lat), [x, y] = put(p);
    dot.setAttribute('cx', x.toFixed(1)); dot.setAttribute('cy', y.toFixed(1));
    dot.classList.toggle('low', p[2] < 0);
  };
  turn(star.hour);
  return { el, turn };
}
