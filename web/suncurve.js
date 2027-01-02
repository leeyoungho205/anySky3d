// 아래쪽 시간 막대: 그날 태양이 지나는 길을 그리고 해를 끌어 시각을 바꾼다.
import { hhmm, svg } from './format.js';

export function drawArc(el, path, minute, range) {
  const w = el.clientWidth, hgt = el.clientHeight;
  if (!w) return;
  const base = hgt - 20, top = 12;
  const x = (m) => ((m - range[0]) / (range[1] - range[0])) * w;
  // 하지 남중 고도(약 76°)를 맨 위로 고정해 계절 차이가 그대로 보이게 한다
  const y = (el) => base - (Math.max(el, -6) / 78) * (base - top);
  const at = (m) => {
    const i = Math.min(143, Math.max(0, m / 10)), k = Math.floor(i);
    return path.curve[k] + (path.curve[k + 1] - path.curve[k]) * (i - k);
  };
  const line = (a, b) => {
    let d = '';
    for (let m = a; m < b; m += 10) d += `${d ? 'L' : 'M'}${x(m).toFixed(1)} ${y(at(m)).toFixed(1)}`;
    return `${d}L${x(b).toFixed(1)} ${y(at(b)).toFixed(1)}`;
  };
  const { rise, set } = path;
  const up = at(minute) > 0;
  const orbX = Math.min(w - 10, Math.max(10, x(minute)));
  const label = (m, t) => svg('text', { x: x(m), y: hgt - 3, 'text-anchor': 'middle' }, t);
  el.replaceChildren(
    svg('path', { class: 'day', d: `${line(rise, set)}L${x(set)} ${base}L${x(rise)} ${base}Z` }),
    svg('line', { class: 'base', x1: 0, x2: w, y1: base, y2: base }),
    svg('path', { class: 'curve', d: line(rise, set) }),
    label(rise, `해뜸 ${hhmm(rise)}`), w > 260 ? label(720, '12시') : '', label(set, `해짐 ${hhmm(set)}`),
    svg('line', { class: 'base', x1: orbX, x2: orbX, y1: y(at(minute)), y2: base }),
    svg('circle', { class: `orb${up ? '' : ' down'}`, cx: orbX, cy: y(at(minute)), r: 8 }),
  );
}
