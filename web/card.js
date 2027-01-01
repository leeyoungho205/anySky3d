// 고른 건물·땅의 일조 보고서
import { about, mapLinks } from './building.js';
import { dir8, h, hhmm, span, svg } from './format.js';

const OK = 'M5 12.5l4.5 4.5L19 7.5';
const NO = 'M12 7v6.5M12 17.2v.1M12 2.8l9.6 17.4H2.4z';

function timeline(e, minute) {
  const W = 300, a = 300, b = 1200;
  const x = (m) => ((m - a) / (b - a)) * W;
  const el = svg('svg', { viewBox: `0 0 ${W} 34`, role: 'img', 'aria-label': `해 드는 시간: ${e.spans.map((s) => s.map(hhmm).join('~')).join(', ') || '없음'}` });
  el.append(svg('rect', { class: 'unlit', x: 0, y: 2, width: W, height: 14, rx: 4 }));
  for (const s of e.spans) {
    el.append(svg('rect', { class: 'lit', x: x(s[0]), y: 2, width: Math.max(1.5, x(s[1]) - x(s[0])), height: 14, rx: 2 },
      svg('title', {}, s.map(hhmm).join(' ~ '))));
  }
  if (minute != null) el.append(svg('line', { class: 'now', x1: x(minute), x2: x(minute), y1: 0, y2: 18 }));
  for (const m of [360, 540, 720, 900, 1080]) el.append(svg('text', { x: x(m), y: 31, 'text-anchor': 'middle' }, `${m / 60}시`));
  return h('div', { class: 'span' }, el);
}

function floorChart(floors, current) {
  const W = 300, L = 34, n = floors.length;
  const row = Math.max(2, Math.min(12, 170 / n)), H = row * n, gap = row >= 5 ? 2 : 0;
  const x = (m) => L + (m / 480) * (W - L);
  const y = (i) => H - (i + 1) * row;
  const tip = h('span', { class: 'tip' });
  const say = (f) => { tip.textContent = f ? `${f.floor}층 ${span(f.total_8_16)}` : ''; };
  const el = svg('svg', { viewBox: `0 0 ${W} ${H + 18}`, role: 'img', 'aria-label': '층마다 8시부터 16시까지 해가 드는 시간' });
  floors.forEach((f, i) => {
    const g = svg('g', {},
      svg('rect', { class: 'unlit', x: L, y: y(i), width: W - L, height: Math.max(1, row - gap) }),
      svg('rect', { class: f.meets ? 'lit' : 'miss', x: L, y: y(i), width: x(f.total_8_16) - L, height: Math.max(1, row - gap), rx: gap }),
      svg('rect', { x: 0, y: y(i), width: W, height: row, fill: 'transparent', stroke: 'none' }));
    g.addEventListener('pointerenter', () => say(f));
    el.append(g);
  });
  el.addEventListener('pointerleave', () => say(null));
  const every = n <= 6 ? 1 : n <= 14 ? 2 : n <= 30 ? 5 : 10;
  floors.forEach((f, i) => {
    if (f.floor === 1 || f.floor % every === 0) el.append(svg('text', { x: L - 6, y: y(i) + row / 2 + 4, 'text-anchor': 'end' }, `${f.floor}층`));
  });
  const here = floors.findIndex((f) => f.floor === current);
  if (here >= 0) el.append(svg('path', { class: 'here', d: `M${W + 9} ${y(here) + row / 2 - 4}l-7 4 7 4z` }));
  for (const m of [0, 240, 480]) el.append(svg('text', { x: x(m), y: H + 14, 'text-anchor': m ? (m === 480 ? 'end' : 'middle') : 'start' }, `${m / 60}시간`));
  const mixed = floors.some((f) => f.meets) && floors.some((f) => !f.meets);
  return h('div', { class: 'floors' }, tip, el,
    mixed && h('p', { class: 'key' }, h('i', { class: 'k-ok' }), '기준 충족', h('i', { class: 'k-no' }), '미달', here >= 0 && h('i', { class: 'k-here' }), here >= 0 && '누른 층'));
}

function floorHeadline(floors) {
  const ok = floors.filter((f) => f.meets);
  if (ok.length === floors.length) return '모든 층이 기준을 채웁니다';
  if (!ok.length) return '모든 층이 기준에 못 미칩니다';
  // 위로 갈수록 좋아지는 보통의 경우만 "몇 층부터"라고 말한다
  const from = floors.findIndex((f) => f.meets);
  return floors.slice(from).every((f) => f.meets) ? `${floors[from].floor}층부터 기준을 채웁니다` : `${floors.length}개 층 가운데 ${ok.length}개 층이 기준을 채웁니다`;
}

/** 이름, 용도, 주소, 안에 든 곳 */
function identity(b) {
  const a = about(b), [naver, kakao] = [mapLinks(b.inside).naver, mapLinks(b.inside, a.name).kakao];
  const out = (href, t) => h('a', { class: 'link', href, target: '_blank', rel: 'noopener' }, t);
  const full = [a.name, a.dong].filter(Boolean).join(' '), list = a.places.slice(0, 8), rest = a.places.slice(8);
  const item = (p) => h('li', {}, p.name, p.kind && h('small', {}, p.kind));
  return { full, el: h('div', { class: 'who' },
    h('dl', { class: 'facts' }, ...[['용도', a.use], ['동', a.dong], ['주소', a.address], ['층수', a.levels && `지상 ${a.levels}층`], ['세대', a.flats && `${a.flats}세대`], ['준공', a.built && `${a.built}년`]].filter((v) => v[1]).flatMap(([k, v]) => [h('dt', {}, k), h('dd', {}, v)])),
    list.length ? h('ul', { class: 'in', 'aria-label': '이 건물에 있는 곳' }, ...list.map(item)) : '',
    rest.length ? h('details', {}, h('summary', {}, `${rest.length}곳 더 보기`), h('ul', { class: 'in' }, ...rest.map(item))) : '',
    h('p', { class: 'note' }, a.wait ? '이름과 용도를 더 찾는 중입니다.' : a.failed ? '건물 이름 서버가 답하지 않습니다. 잠시 뒤에 건물을 다시 눌러 보세요.' : a.from.length ? `자료: ${a.from.join(', ')}` : '등록된 이름과 용도를 찾지 못했습니다. 아래 지도에서 확인해 보세요.'),
    h('div', { class: 'acts' }, out(naver, '네이버 지도에서 보기'), out(kakao, '카카오맵에서 보기'))) };
}

export function renderCard(card, r, ctx) {
  const e = r.exposure, b = r.building;
  const winter = r.date[1] === 12 && (r.date[2] === 21 || r.date[2] === 22);
  const day = winter ? '동지' : `${r.date[1]}월 ${r.date[2]}일`;
  const keep = card.scrollTop, who = b && identity(b), size = b && `${Math.round(b.height)} m 건물, 약 ${b.floors}층`;
  const shown = document.activeElement?.id === 'floors-range';
  card.replaceChildren(...[
    h('button', { class: 'icon x', 'aria-label': '닫기', onclick: ctx.close }, svg('svg', { viewBox: '0 0 24 24' }, svg('path', { d: 'M6 6l12 12M18 6 6 18' }))),
    h('h2', {}, b ? who.full || size : '땅 위의 한 지점'),
    who?.full && h('p', { class: 'sub' }, size),
    who?.el,
    b && h('h3', {}, '볕 드는 시간'),
    h('p', { class: 'sub' }, b
      ? `${dir8(b.wall)}쪽 벽 ${b.floor}층 높이에서 잰 값${b.known || b.height !== b.original ? '' : '. 높이 정보가 없어 5 m로 둔 건물입니다'}`
      : `해발 약 ${Math.round(r.elev)} m. 지면 0.5 m 위에서 잰 값`),
    // 기준은 주택의 창을 놓고 따지는 것이라 땅에는 판정을 붙이지 않는다
    b ? h('p', { class: `verdict ${e.meets ? 'ok' : 'no'}` },
      svg('svg', { viewBox: '0 0 24 24', 'aria-hidden': 'true' }, svg('path', { d: e.meets ? OK : NO })),
      `${day} 일조 기준 ${e.meets ? '충족' : '미달'}`) : h('p', { class: 'verdict' }, `${day}에 해 드는 시간`),
    h('dl', { class: 'facts' },
      h('dt', {}, `9~15시 연속${b ? ' (기준 2시간)' : ''}`), h('dd', {}, span(e.longest_9_15)),
      h('dt', {}, `8~16시 합계${b ? ' (기준 4시간)' : ''}`), h('dd', {}, span(e.total_8_16)),
      h('dt', {}, '하루 전체'), h('dd', {}, span(e.total_day))),
    timeline(e, ctx.heat ? null : ctx.minute),
    !winter && b && h('button', { class: 'link', onclick: ctx.toWinter }, '기준일인 동지로 보기'),
  ].filter(Boolean));
  if (b) {
    if (r.floors.length > 1) card.append(h('h3', {}, floorHeadline(r.floors)), floorChart(r.floors, b.floor));
    const max = Math.max(30, Math.ceil(b.original / 3.3 * 1.5));
    const out = h('output', {}, `${b.floors}층`);
    const input = h('input', { type: 'range', id: 'floors-range', min: 1, max, value: b.floors, 'aria-label': '건물 층수' });
    input.addEventListener('input', () => { out.textContent = `${input.value}층`; });
    input.addEventListener('change', () => ctx.setFloors(+input.value));
    card.append(h('div', { class: 'edit' },
      h('label', { for: 'floors-range' }, '이 건물이 몇 층이라면?', out), input,
      h('div', { class: 'acts' },
        Math.abs(b.height - b.original) > 0.01 && h('button', { class: 'link', onclick: () => ctx.setFloors(0) }, '원래 높이로'),
        h('button', { class: 'link', onclick: () => ctx.skyHere(r.at[0], r.at[2], true) }, '옥상에서 하늘 보기'),
        h('button', { class: 'link', onclick: () => ctx.recenter(r.lat, r.lon) }, '여기를 중심으로 다시 만들기'))));
    if (shown) input.focus();
  } else {
    card.append(h('div', { class: 'acts' }, h('button', { class: 'link', onclick: () => ctx.skyHere(r.at[0], r.at[2]) }, '여기 서서 하늘 보기'), h('button', { class: 'link', onclick: () => ctx.recenter(r.lat, r.lon) }, '여기를 중심으로 다시 만들기')));
  }
  card.append(h('p', { class: 'note' }, '참고용 계산입니다. 나무, 발코니, 영역 밖의 산과 건물은 들어 있지 않습니다. 기준은 법원이 일조권 침해를 따질 때 흔히 쓰는 값입니다.'));
  card.hidden = false;
  card.scrollTop = keep;
}
