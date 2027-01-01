// 달 모양 그림과 해·지구·달 배치도
import { svg } from './format.js';

/** 밝은 부분의 윤곽. elong: 0 삭, 90 상현(오른쪽이 밝음), 180 망, 270 하현 */
export function phasePath(elong, r) {
  const e = ((elong % 360) + 360) % 360, k = Math.cos((e * Math.PI) / 180) * r;
  const right = e < 180;
  // 바깥 반원 + 안쪽 타원
  const inner = Math.abs(k).toFixed(2), bulge = (k > 0) === right ? 0 : 1;
  return `M0 ${-r}A${r} ${r} 0 0 ${right ? 1 : 0} 0 ${r}A${inner} ${r} 0 0 ${bulge} 0 ${-r}Z`;
}
/** tilt: 밝은 쪽이 향하는 각도(0 위, 90 오른쪽). 없으면 똑바로 세운다. */
export function moonIcon(elong, size, label, tilt) {
  const r = size / 2 - 1, turn = tilt == null ? 0 : tilt - (elong < 180 ? 90 : 270);
  return svg('svg', { class: 'moon', width: size, height: size, viewBox: `${-size / 2} ${-size / 2} ${size} ${size}`, ...(label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': 'true' }) },
    svg('circle', { class: 'dark', r }), svg('path', { class: 'bright', d: phasePath(elong, r), transform: `rotate(${turn.toFixed(0)})` }));
}

/** 지구 북극 위에서 내려다본 그림. 햇빛은 오른쪽에서 온다. */
export function orbitDiagram(elong) {
  const W = 232, H = 158, cx = 88, cy = H / 2, R = 52, a = (elong * Math.PI) / 180;
  const mx = cx + R * Math.cos(a), my = cy - R * Math.sin(a);
  const half = (x, y, r) => [svg('circle', { class: 'dark', cx: x, cy: y, r }), svg('path', { class: 'bright', d: `M${x} ${y - r}A${r} ${r} 0 0 1 ${x} ${y + r}Z` })];
  const el = svg('svg', { class: 'orbit', viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': `지구 둘레에서 달의 위치: 해 쪽에서 ${Math.round(elong)}도` });
  for (const y of [25, 52, 106, 133]) el.append(svg('path', { class: 'ray', d: `M228 ${y}H192m6 -4l-6 4 6 4` }));
  el.append(
    svg('circle', { class: 'ring', cx, cy, r: R }),
    svg('path', { class: 'sight', d: `M${cx} ${cy}L${mx.toFixed(1)} ${my.toFixed(1)}` }),
    svg('g', { class: 'earth' }, ...half(cx, cy, 13)), svg('g', { class: 'moon' }, ...half(mx, my, 9)),
    svg('text', { x: cx - 27 * Math.cos(a), y: cy + 24 * Math.sin(a) + 5, 'text-anchor': 'middle' }, '지구'),
    svg('text', { x: 196, y: cy + 5 }, '햇빛'),
  );
  for (const [d, t] of [[0, '삭'], [90, '상현'], [180, '망'], [270, '하현']]) {
    const q = (d * Math.PI) / 180;
    el.append(svg('text', { class: 'mute', x: cx + (R + 24) * Math.cos(q), y: cy - (R + 17) * Math.sin(q) + 4, 'text-anchor': 'middle' }, t));
  }
  return el;
}
