// 하늘 보기: 해돋이, 달 모양, 별의 일주 운동
import { dir16, h, hhmm, span } from './format.js';
import { globe } from './globe.js';
import { moonIcon, orbitDiagram } from './moon.js';
import { drawSkyBar } from './skyline.js';

const $ = (id) => document.getElementById(id);
const clock = (m) => hhmm(((Math.round(m) % 1440) + 1440) % 1440);
const addDays = (date, n) => new Date(Date.parse(`${date}T00:00Z`) + n * 864e5).toISOString().slice(0, 10);
const md = (date) => { const [, m, d] = date.split('-').map(Number); return `${m}월 ${d}일`; };
const dayOf = (date, m) => addDays(date, Math.floor(m / 1440));
/** 재생 빠르기: 1밀리초에 몇 분. year는 1초에 며칠 */
const PACE = { slow: 0.008, mid: 0.02, fast: 0.06 }, DAYS = 10;
/** 같은 시각에 본 별이 하루에 더 도는 만큼을 시간으로 */
const DRIFT = 3.9426 / 60;
/** 표면 온도(K) → 별빛의 색 */
const HUE = [[10000, '푸른 흰색'], [7500, '흰색'], [6000, '노르스름한 흰색'], [5000, '노란색'], [3800, '주황색'], [0, '붉은색']];
const ICON = { play: 'M8 5.5v13l10.5-6.5z', stop: 'M7 5.5h3.5v13H7zM13.5 5.5H17v13h-3.5z' };
const FACING = {
  0: ['북쪽 하늘', '별들이 북극성을 가운데 두고 시계 반대 방향으로 돕니다.'],
  90: ['동쪽 하늘', '별들이 지평선에서 오른쪽 위로 비스듬히 떠오릅니다.'],
  180: ['남쪽 하늘', '별들이 왼쪽(동)에서 오른쪽(서)으로 활 모양을 그리며 지나갑니다.'],
  270: ['서쪽 하늘', '별들이 오른쪽 아래로 비스듬히 집니다.'],
};

export function createSky({ engine, state, redraw, save, toast, turn, head: turnHead }) {
  const s = {
    minute: null, info: null, month: [], now: null, target: 'rise', big: true, ghosts: true,
    opt: { land: true, air: true, constellations: true, trail: 'play', dust: true, track: true, moon: 1, paths: false, circles: false },
    range: [0, 1440], labels: [], ghostEls: [], far: 'none', playing: 0,
    // 궤적이 자라기 시작한 시각, 날마다 넘기기로 지난 날수, 따라가는 별
    from: 0, days: null, star: null, report: null, lock: false, globe: null,
  };
  const ymd = () => state.date.split('-').map(Number);

  // ---- 계산 ----
  const hours = () => (s.days != null ? Math.min(360, s.days) * DRIFT : Math.min(1439, Math.max(0, s.minute - s.from)) / 60);
  function sendOptions() {
    const m = state.mode, star = m === 'star';
    // 별을 고정하고 볼 때는 별이 움직이지 않으니 궤적도 없다
    const trail = !star || s.lock ? 0 : s.opt.trail === 'play' ? hours() : s.opt.trail;
    engine.set_sky_options(JSON.stringify({
      land: s.opt.land, air: s.opt.air,
      constellations: star && s.opt.constellations, trail, dust: s.opt.dust, yearly: s.days != null,
      movers: m === 'sun' && s.opt.track ? 'sun' : star && s.days == null ? 'planets' : '', mover_trail: m === 'sun' ? (s.minute - s.range[0]) / 60 : trail,
      moon: m === 'moon' && s.big ? 8 : star && s.days != null ? 0 : 1, paths: m === 'sun' && s.opt.paths, circles: star && s.opt.circles,
    }));
  }
  function applyOptions() { sendOptions(); makeLabels(); $('lines').setAttribute('aria-pressed', String(s.opt.constellations)); }
  function applyTime() {
    s.from = Math.min(s.from, s.minute);
    sendOptions();
    s.now = engine.set_sky_time(...ymd(), s.minute);
    $('sky-time').value = s.minute;
    $('sky-time').setAttribute('aria-valuetext', `${md(dayOf(state.date, s.minute))} ${clock(s.minute)}`);
    $('sky-clock').textContent = clock(s.minute);
    $('sky-day').textContent = dayOf(state.date, s.minute).split('-').map(Number).join('. ');
    s.report = state.mode === 'star' ? JSON.parse(engine.star_report() || 'null') : null;
    if (s.report) s.globe?.turn(s.report.hour);
    drawBar();
    redraw();
  }
  function marks() {
    const e = s.info.events, out = [];
    const add = (name, minute) => { if (minute != null && minute > s.range[0] && minute < s.range[1]) out.push({ name, minute }); };
    if (state.mode === 'sun') {
      const rise = s.target === 'rise';
      add(rise ? '해돋이' : '해넘이', (rise ? e.sunrise : e.sunset)?.minute);
      add(rise ? '밝아짐' : '어두워짐', (rise ? e.dawn : e.dusk)[0]);
    } else if (state.mode === 'moon') {
      add('달뜸', e.moonrise?.minute); add('달짐', e.moonset?.minute); add('해넘이', e.sunset?.minute); add('해돋이', e.sunrise?.minute);
    } else {
      add('해넘이', e.sunset?.minute); add('해돋이', e.sunrise?.minute); add('별이 다 보임', e.dusk[2]);
    }
    return out;
  }
  const drawBar = () => s.info && drawSkyBar($('sky-svg'), s.info, s.minute, marks());

  /** 날짜나 자리가 바뀐 뒤: 그날의 사건을 다시 구한다 */
  function applyDay({ keep = true } = {}) {
    engine.set_sky_time(...ymd(), s.minute ?? 720);
    if (state.mode === 'sun') {
      const old = s.info && s.sunAt;
      s.info = JSON.parse(engine.sky_events(0, 1440));
      const e = s.target === 'rise' ? s.info.events.sunrise : s.info.events.sunset;
      s.sunAt = e.minute;
      s.range = [e.minute - 100, e.minute + 100];
      s.minute = keep && old ? Math.min(s.range[1], Math.max(s.range[0], s.minute + e.minute - old)) : s.minute ?? e.minute;
      // 막대의 해·달 곡선을 보이는 범위에 맞춘다
      const part = JSON.parse(engine.sky_events(...s.range));
      Object.assign(s.info, { sun: part.sun, moon: part.moon, from: part.from, to: part.to });
    } else {
      s.sunAt = null;
      s.range = state.mode === 'moon' ? [720, 2160] : [960, 1920];
      s.minute = Math.min(s.range[1], Math.max(s.range[0], s.minute));
      s.info = JSON.parse(engine.sky_events(...s.range));
      if (state.mode === 'moon') {
        // 남중과 달짐은 자정을 넘기기도 하므로, 이날 뜬 달을 질 때까지 따라간다
        const rise = JSON.parse(engine.sky_events(0, 1440)).events.moonrise, from = rise ? rise.minute + 1 : 0;
        const e = JSON.parse(engine.sky_events(from, from + 1500)).events;
        s.day = { moonrise: rise, moon_noon: e.moon_noon, moonset: e.moonset };
      }
    }
    Object.assign($('sky-time'), { min: s.range[0], max: s.range[1] });
    for (const i of document.querySelectorAll('.date2, #date')) i.value = state.date;
    applyOptions();
    applyTime();
    if (state.mode === 'moon') makeMonth();
    drawInfo();
  }

  // ---- 달 ----
  function makeMonth() {
    s.month = JSON.parse(engine.moon_month(s.minute));
    const iso = (d) => `${d[0]}-${String(d[1]).padStart(2, '0')}-${String(d[2]).padStart(2, '0')}`;
    $('moon-strip').replaceChildren(...s.month.map((d) => {
      const date = iso(d.date), on = date === state.date;
      return h('button', { type: 'button', 'aria-pressed': String(on), 'aria-label': `음력 ${d.lunar.day}일, ${d.name}, 양력 ${md(date)}`, onclick: () => { stop(); setDate(date); } },
        moonIcon(d.elong, 20), h('span', {}, d.lunar.day));
    }));
    const on = $('moon-strip').querySelector('[aria-pressed=true]'), box = $('moon-strip');
    if (on) box.scrollLeft = on.offsetLeft - box.clientWidth / 2 + 16;
    s.ghostEls = s.month.map((d) => ({ d, el: h('span', { class: 'ghost' }, moonIcon(d.elong, 24, null, d.tilt), `${d.lunar.day}일`), now: iso(d.date) === state.date }));
    s.ghostDirs = new Float64Array(s.month.flatMap((d) => [d.az, d.alt]));
    makeLabels();
  }
  const today = () => s.month.find((d) => d.date.join() === ymd().join());

  // ---- 이름표 ----
  function makeLabels() {
    s.labels = JSON.parse(engine.sky_labels()).map(([name, kind]) => ({ kind, el: h('span', { class: kind }, name) }));
    const ghosts = state.mode === 'moon' && s.ghosts ? s.ghostEls.map((g) => g.el) : [];
    $('sky-labels').replaceChildren(...s.labels.map((l) => l.el), ...ghosts, ring);
  }
  const ring = h('i', { class: 'ring', hidden: true });
  const ORDER = { dir: 0, mark: 1, moon: 2, planet: 3, star: 4, con: 5, sun: 9 };
  function placeLabels() {
    const box = $('sky-labels'), W = box.clientWidth, H = box.clientHeight, p = engine.label_points(), used = [];
    const fit = (r) => r[0] > 4 && r[2] < W - 4 && r[1] > 0 && r[3] < H && !used.some((u) => r[0] < u[2] && r[2] > u[0] && r[1] < u[3] && r[3] > u[1]);
    const list = s.labels.map((l, i) => ({ ...l, l, i })).sort((a, b) => ORDER[a.kind] - ORDER[b.kind]);
    const px = H / (2 * Math.tan(((engine.look()[2] / 2) * Math.PI) / 180)) * Math.min(1, W / H || 1);
    const moonR = 0.0046 * (state.mode === 'moon' && s.big ? 8 : 1) * px;
    for (const { l, i, kind } of list) {
      const show = p[i * 3 + 2] && kind !== 'sun' && !(kind === 'moon' && state.mode === 'moon');
      let ok = false;
      if (show) {
        const [w, t] = l.size ??= [l.el.offsetWidth, l.el.offsetHeight];
        const x = p[i * 3] * W, y = p[i * 3 + 1] * H;
        const below = kind === 'moon' ? moonR + 4 : s.report && l.el.textContent === s.report.name ? 17 : 7;
        const top = kind === 'con' ? y - t / 2 : kind === 'dir' ? y + 6 : kind === 'mark' ? y - t - 8 : y + below;
        const r = [x - w / 2, top, x + w / 2, top + t];
        ok = kind === 'dir' ? x > 10 && x < W - 10 && y > 0 && y < H : fit(r);
        if (ok) { used.push(r); l.el.style.transform = `translate(${r[0]}px,${r[1]}px)`; }
      }
      l.el.style.visibility = ok ? 'visible' : 'hidden';
    }
    if (state.mode === 'moon' && s.ghosts && s.ghostDirs) {
      const q = engine.project_sky(s.ghostDirs);
      s.ghostEls.forEach((g, i) => {
        const ok = q[i * 3 + 2] && !g.now && g.d.alt > 0;
        g.el.style.visibility = ok ? 'visible' : 'hidden';
        if (ok) g.el.style.transform = `translate(${q[i * 3] * W - 20}px,${q[i * 3 + 1] * H - 12}px)`;
      });
    }
    const at = state.mode === 'star' ? engine.star_point() : [];
    ring.hidden = !at[2];
    if (at[2]) ring.style.transform = `translate(${at[0] * W - 15}px,${at[1] * H - 15}px)`;
    $('needle').style.transform = `rotate(${-engine.look()[0]}deg)`;
    for (const b of document.querySelectorAll('[data-face]')) b.setAttribute('aria-pressed', String(facing() === +b.dataset.face));
  }
  const facing = () => (Math.round(engine.look()[0] / 90) % 4) * 90;

  // ---- 설명 창 ----
  const facts = (rows) => h('dl', { class: 'facts' }, ...rows.filter((r) => r && r[1] != null).flatMap(([a, b]) => [h('dt', {}, a), h('dd', {}, b)]));
  const toggle = (text, on, f) => h('label', { class: 'toggle' }, h('input', { type: 'checkbox', checked: on, onchange: (e) => f(e.target.checked) }), text);
  const opt = (k, text, invert) => toggle(text, invert ? !s.opt[k] : s.opt[k], (v) => {
    s.opt[k] = invert ? !v : v;
    applyOptions();
    if (k === 'land') applyDay(); else { applyTime(); drawInfo(); }
    save();
  });
  const at = (e, withDir) => e && `${e.minute >= 1439.5 ? '다음 날 ' : ''}${clock(e.minute)}${withDir ? ` ${dir16(e.az)}` : ''}`;
  function drawInfo() {
    const e = s.info.events, sum = $('info').querySelector('summary'), body = $('info-body');
    const head = (a, b) => sum.replaceChildren(h('strong', {}, a), h('span', {}, b));
    if (state.mode === 'sun') {
      const rise = s.target === 'rise', ev = rise ? e.sunrise : e.sunset, seen = rise ? s.info.seen_rise : s.info.seen_set;
      const word = rise ? '해돋이' : '해넘이';
      head(`${word} ${clock(ev.minute)}`, `${dir16(ev.az)}쪽 ${Math.round(ev.az)}°`);
      const late = seen ? (Math.round(seen.minute) - Math.round(ev.minute)) * (rise ? 1 : -1) : null;
      body.replaceChildren(
        h('div', { class: 'seg', role: 'group', 'aria-label': '해돋이와 해넘이' }, ...[['rise', '해돋이'], ['set', '해넘이']].map(([k, t]) =>
          h('button', { type: 'button', 'aria-pressed': String(s.target === k), onclick: () => turn(() => { s.target = k; enter('sun'); }) }, t))),
        facts([
          ['지평선 기준', clock(ev.minute)],
          s.opt.land && ['이 자리에서 보이는 때', seen ? clock(seen.minute) : '보이지 않음'],
          [rise ? '하늘이 밝아지기 시작' : '하늘이 어두워짐', (rise ? e.dawn : e.dusk)[0] != null ? clock((rise ? e.dawn : e.dusk)[0]) : null],
          ['낮의 길이', span(Math.round(e.sunset.minute - e.sunrise.minute))],
          ['한낮의 해 높이', e.noon && `${Math.round(e.noon.alt)}°`],
        ]),
        s.opt.land && late >= 3 ? h('p', { class: 'say' }, `산이나 건물에 가려 지평선 기준보다 ${span(late)} ${rise ? '늦게 보입니다' : '일찍 사라집니다'}.`) : '',
        s.opt.land && (!seen || late >= 20) ? h('button', { type: 'button', class: 'link', onclick: () => { if (engine.stand_high()) { enter('sun'); save(); } else toast('둘레에 올라설 건물이 없습니다.'); } }, '가장 높은 옥상에 서기') : '',
        s.opt.land && late != null && late <= -1 ? h('p', { class: 'note' }, `서 있는 곳이 높아 지평선 너머가 조금 더 보입니다. 그래서 ${-late}분 ${rise ? '일찍 뜹니다' : '늦게 집니다'}.`) : '',
        s.opt.land && s.far === 'loading' ? h('p', { class: 'note' }, '먼 산의 높이를 받는 중입니다. 받고 나면 시각이 달라질 수 있습니다.') : '',
        s.opt.land && s.far === 'lost' ? h('p', { class: 'note' }, '먼 산 자료를 받지 못해 가까운 지형만 계산했습니다.') : '',
        opt('track', '해가 지나온 길'), opt('paths', `계절마다 해가 ${rise ? '뜨는' : '지는'} 곳`), opt('land', '산과 건물'));
    } else if (state.mode === 'moon') {
      const d = today();
      if (!d) return;
      const l = d.lunar;
      head(d.name, `음력 ${l.leap ? '윤' : ''}${l.month}월 ${l.day}일, ${Math.round(d.lit * 100)}% 밝음`);
      const low = s.now[3] < 0, up = e.moonrise;
      body.replaceChildren(
        h('div', { class: 'moon-row' }, moonIcon(d.elong, 72, `${d.name} 모양`), orbitDiagram(d.elong)),
        low && up && up.minute > s.minute ? h('button', { type: 'button', class: 'link', onclick: () => { s.minute = Math.min(s.range[1], Math.round(up.minute + 90)); applyTime(); makeMonth(); drawInfo(); lookAtMoon(); save(); } }, `달 뜬 뒤(${clock(up.minute + 90)})로 가기`)
          : low ? h('p', { class: 'say' }, '지금은 달이 지평선 아래에 있습니다.') : h('button', { type: 'button', class: 'link', onclick: () => { lookAtMoon(); save(); } }, '달 쪽 보기'),
        facts([['이날 뜨는 때', at(s.day.moonrise, true) ?? '없음'], ['가장 높은 때', s.day.moon_noon ? `${at(s.day.moon_noon)}, ${Math.round(s.day.moon_noon.alt)}°` : '없음'], ['지는 때', at(s.day.moonset, true) ?? '없음'], ['지구에서 거리', `${Math.round(d.dist / 1000).toLocaleString('ko-KR')}천 km`]]),
        h('p', { class: 'say' }, '같은 시각에 보면 달은 날마다 동쪽으로 약 13° 옮겨 가며 모양이 바뀝니다.'),
        toggle('달을 8배로 크게', s.big, (v) => { s.big = v; applyOptions(); applyTime(); save(); }),
        toggle('다른 날의 달도 함께', s.ghosts, (v) => { s.ghosts = v; makeLabels(); redraw(); save(); }),
        opt('land', '산과 건물'));
    } else {
      const live = h('div', { class: 'live' });
      s.globe = globe(s.info.lat, s.report, nameOf(s.report));
      const list = h('select', { id: 'follow', 'aria-label': '따라갈 별 고르기', onchange: (ev) => follow(ev.target.value) },
        h('option', { value: '' }, s.report ? '고른 별 놓기' : '별을 누르거나 여기서 고르기'),
        ...[['밝은 별', 'star'], ['행성', 'planet']].map(([label, kind]) => h('optgroup', { label }, ...named(kind).map((n) => h('option', { value: n, selected: n === s.report?.name }, n)))));
      const day = s.report?.day, top = day && day.top.minute, can = top > s.range[0] && top < s.range[1];
      body.replaceChildren(live, list,
        s.report && day ? h('div', { class: 'links' },
          h('button', { type: 'button', class: 'link', onclick: () => { lookAtStar(); save(); } }, '이 별 쪽 보기'),
          can ? h('button', { type: 'button', class: 'link', onclick: () => { stop(); s.days = null; s.minute = Math.round(top); applyTime(); lookAtStar(); drawInfo(); save(); } }, '가장 높은 때로') : '') : '',
        s.globe.el,
        toggle('별을 고정하고 땅이 도는 것 보기', s.lock, (v) => { s.lock = v; engine.lock_stars(v); applyTime(); drawInfo(); save(); }),
        opt('dust', '궤적에 빛가루'), opt('circles', '천구의 적도(파랑)와 황도(노랑)'), opt('air', '대기를 걷어 낮에도 별 보기', true), opt('land', '산과 건물'));
      drawLive();
    }
  }

  // ---- 별 ----
  const named = (kind) => s.labels.filter((l) => l.kind === kind).map((l) => l.el.textContent);
  const nameOf = (r) => r && (r.name ?? `${r.mag.toFixed(1)}등급 별`);
  /** 재생하는 동안 바뀌는 부분. 단추와 고르기 상자는 그대로 둔다 */
  function drawLive() {
    const live = $('info-body').querySelector('.live'), sum = $('info').querySelector('summary'), e = s.info.events, r = s.report, lat = s.info.lat;
    if (!live) return;
    const say = (...t) => h('p', { class: 'say' }, ...t), head = (a, b) => sum.replaceChildren(h('strong', {}, a), h('span', {}, b));
    const dark = s.now[6] > 2 ? '' : say(`지금은 하늘이 밝아 별이 보이지 않습니다.${e.dusk[2] ? ` ${clock(e.dusk[2])}부터 잘 보입니다.` : ''}`);
    const year = s.days == null ? '' : say(`같은 시각에 ${s.days}일을 넘겼습니다. 별은 날마다 약 1°씩, 모두 ${Math.round(s.days * 0.9856)}° 더 돌았습니다. 지구가 해 둘레를 돌기 때문입니다.`);
    const turned = s.lock ? say('별은 가만히 있고 땅이 돕니다. 지구가 서쪽에서 동쪽으로 하루에 한 바퀴 돌기 때문에, 땅에 선 우리에게는 별이 동쪽에서 서쪽으로 도는 것처럼 보입니다.') : '';
    if (r) {
      const d = r.day, kind = !d ? '뜨지 않는 별' : d.always ? '지지 않는 별' : '뜨고 지는 별';
      head(nameOf(r), r.planet ? '행성' : kind);
      const why = !d ? `이곳에서는 하루 내내 지평선 아래에 있습니다. 천구의 북극에서 ${Math.round(90 - r.dec)}° 떨어져 있어 더 남쪽으로 가야 보입니다(전몰성).`
        : d.always ? `천구의 북극에서 ${d.from_pole.toFixed(d.from_pole < 10 ? 1 : 0)}° 떨어져 있습니다. 북극의 높이 ${lat.toFixed(1)}°보다 가까워 지평선 아래로 내려가지 않습니다(주극성).`
          : `${dir16(d.rise.az)}쪽에서 떠서 ${span(Math.round(d.set.minute - d.rise.minute))} 뒤 ${dir16(d.set.az)}쪽으로 집니다${r.planet ? '' : '(출몰성)'}.`;
      const hue = r.planet ? null : HUE.find((v) => r.temp >= v[0])[1];
      live.replaceChildren(say(why), year, turned, dark, facts([
        d?.rise && ['뜨는 때', at(d.rise, true)], d && ['가장 높은 때', `${at(d.top)}, ${Math.round(d.top.alt)}°`], d?.set && ['지는 때', at(d.set, true)],
        ['지금 높이', r.alt > 0 ? `${Math.round(r.alt)}° (${dir16(r.az)})` : '지평선 아래'],
        ['밝기', `${r.mag.toFixed(1)}등급`], hue && ['별빛', `${hue}, ${r.temp > 1e4 ? '1만 K 이상' : `약 ${(Math.round(r.temp / 100) * 100).toLocaleString('ko-KR')} K`}`],
      ]), r.planet ? h('p', { class: 'note' }, '행성은 별자리 사이를 조금씩 옮겨 다닙니다.') : '');
      return;
    }
    const f = FACING[facing()];
    head(s.lock ? '별을 고정한 하늘' : f[0], `북극성 높이 ${lat.toFixed(1)}°`);
    live.replaceChildren(s.lock ? '' : say(f[1]), year, turned, dark,
      facts([['한 시간에 도는 각도', '15°'], ['그려진 궤적', s.days != null && s.opt.trail === 'play' ? `${s.days}일` : s.now[9] >= 1 ? span(Math.round(s.now[9])) : '없음'], ['이곳의 위도', `${lat.toFixed(2)}°`]]),
      h('p', { class: 'note' }, '북극성의 높이는 그곳의 위도와 거의 같습니다.'));
  }
  /** 이름으로 고른다. 빈 이름이면 놓는다 */
  function follow(name) {
    if (name) engine.pick_named(name); else engine.clear_star();
    picked();
    if (s.report?.alt > 0) lookAtStar();
    save();
  }
  function picked() {
    applyOptions();
    applyTime();
    s.star = s.report?.name ?? null;
    drawInfo();
  }
  const level = () => { if (s.lock) { engine.lock_stars(false); return () => engine.lock_stars(true); } return () => {}; };
  function lookAtStar() {
    const r = s.report, fov = Math.min(82, engine.look()[2]);
    if (r) lookTo(r.az, r.alt, fov);
  }
  /** aim이 정한 쪽으로 고개를 돌린다 */
  function look(aim) {
    turnHead(() => { const again = level(); aim(); again(); }).then(() => { if (state.mode === 'map') return; if (!s.playing) drawInfo(); save(); });
  }
  function lookTo(az, alt, fov) {
    look(() => {
      face_(az, fov);
      const l = engine.look();
      if (alt > l[1] + fov * 0.3) engine.set_look(l[0], alt - fov * 0.2, fov);
    });
  }
  /** 지평선이 아래쪽 창에 가리지 않는 높이로 그 방위를 본다 */
  function face_(az, fov) {
    const W = $('gl').clientWidth, H = $('gl').clientHeight, a = W / H;
    const narrow = W < 761, info = $('info').getBoundingClientRect();
    const edge = Math.min($('dock').getBoundingClientRect().top, narrow && !$('info').open && info.height ? info.top : H) - 34;
    const short = Math.tan((fov * Math.PI) / 360), long = Math.min(short * Math.max(a, 1 / a), 2.1), v = a < 1 ? long : long / a;
    engine.set_look(az, (Math.atan(((edge / H) * 2 - 1) * v) * 180) / Math.PI, fov);
  }
  /** 떠 있는 달이 화면 밖이거나 창 뒤에 있으면 달 쪽으로 돌린다. 보이면 그대로 둬서 날마다 옮겨 가는 것이 드러나게 한다 */
  function findMoon() {
    if (s.now[3] < 1) return;
    const W = $('gl').clientWidth, H = $('gl').clientHeight, wide = W > 760, [u, v, ok] = engine.project_sky(new Float64Array([s.now[2], s.now[3]]));
    const left = wide && $('info').open ? 370 / W : 0.06, top = (wide ? 50 : 140) / H, bottom = ($('dock').getBoundingClientRect().top - 20) / H;
    if (ok && u > left && u < 0.94 && v > top && v < bottom) return;
    const fov = engine.look()[2];
    face_(s.now[2], fov);
    const l = engine.look(), up = Math.min(30, fov * 0.35);
    if (s.now[3] > l[1] + up) engine.set_look(l[0], s.now[3] - up, fov);
  }
  function lookAtMoon() {
    // 높이 뜬 달은 올려다본다
    lookTo(s.now[2], s.now[3], 60);
  }

  // ---- 재생 ----
  function stop() {
    cancelAnimationFrame(s.playing); clearTimeout(s.playing);
    const was = s.playing;
    s.playing = 0;
    $('sky-play').querySelector('path').setAttribute('d', ICON.play);
    $('sky-play').setAttribute('aria-label', '재생');
    if (was && s.info) {
      s.minute = Math.round(s.minute);
      if (s.days != null) applyDay(); else drawInfo();
      save();
    }
  }
  function play() {
    if (s.playing) { stop(); return; }
    $('sky-play').querySelector('path').setAttribute('d', ICON.stop);
    $('sky-play').setAttribute('aria-label', '멈춤');
    if (state.mode === 'moon') {
      const next = () => { setDate(addDays(state.date, 1)); s.playing = setTimeout(next, 650); };
      s.playing = setTimeout(next, 200);
      return;
    }
    if (state.mode === 'star' && $('pace').value === 'year') { playYear(); return; }
    const rate = state.mode === 'sun' ? 0.004 : PACE[$('pace').value]; // 해는 1초에 4분
    if (s.minute >= s.range[1] - 1) s.from = s.minute = state.mode === 'sun' ? s.range[0] : Math.max(s.range[0], s.info.events.sunset?.minute ?? s.range[0]);
    if (s.days != null) { s.days = null; s.from = s.minute; }
    let last = performance.now(), slow = last;
    const step = (t) => {
      s.minute = Math.min(s.range[1], s.minute + Math.min(100, t - last) * rate);
      last = t;
      applyTime();
      if (state.mode === 'star' && t - slow > 500) { slow = t; drawLive(); }
      if (s.minute >= s.range[1]) { stop(); return; }
      s.playing = requestAnimationFrame(step);
    };
    s.playing = requestAnimationFrame(step);
  }

  /** 같은 시각의 밤하늘을 하루씩 넘긴다(연주 운동) */
  function playYear() {
    if (s.opt.air && s.now[6] <= 2) s.minute = 1290;
    if (s.days == null || s.days >= 365) { s.days = 0; s.start = state.date; }
    makeLabels();
    let last = performance.now(), slow = last, part = s.days;
    const step = (t) => {
      part = Math.min(365, part + Math.min(200, t - last) * DAYS / 1000);
      last = t;
      if (Math.floor(part) !== s.days) {
        s.days = Math.floor(part);
        state.date = addDays(s.start, s.days);
        applyTime();
        if (t - slow > 400 || s.days >= 365) { slow = t; s.info = JSON.parse(engine.sky_events(...s.range)); drawLive(); }
      }
      if (s.days >= 365) { stop(); toast('한 해가 지나 별들이 처음 자리로 돌아왔습니다.'); return; }
      s.playing = requestAnimationFrame(step);
    };
    s.playing = requestAnimationFrame(step);
  }

  // ---- 바깥에서 부르는 것 ----
  function setDate(d) { state.date = d; s.days = null; applyDay(); if (state.mode === 'moon') findMoon(); save(); }
  /** 모드에 들어가며 잘 보이는 시각과 방향으로 맞춘다 */
  function enter(mode, saved) {
    stop();
    state.mode = mode;
    engine.set_sky_mode(true);
    s.info = null;
    s.days = null;
    engine.lock_stars(false);
    engine.clear_star();
    if (mode !== 'star') s.lock = false;
    if (saved?.minute != null) s.minute = saved.minute;
    else s.minute = { sun: null, moon: 1170, star: 1290 }[mode];
    // 들어서자마자 어느 쪽으로 도는지 보이게 한 시간치를 남긴다
    s.from = (s.minute ?? 0) - 60;
    $('trail').value = s.opt.trail;
    applyDay({ keep: false });
    if (mode === 'star' && s.star && engine.pick_named(s.star)) applyTime();
    if (mode === 'sun' && saved?.minute == null) {
      // 실제로 보이기 조금 전
      const seen = s.target === 'rise' ? s.info.seen_rise : s.info.seen_set;
      // 너무 오래 가리는 곳에서는 지평선 기준 시각을 보여 준다
      const t = seen && Math.abs(seen.minute - s.sunAt) < 90 ? seen.minute : s.sunAt;
      s.minute = Math.round(Math.min(s.range[1] - 5, Math.max(s.range[0], t + (s.target === 'rise' ? 6 : -6))));
      applyTime();
    }
    if (saved?.look) engine.set_look(...saved.look);
    else if (mode === 'sun') face_((s.target === 'rise' ? s.info.events.sunrise : s.info.events.sunset).az, 46);
    else if (mode === 'moon') { face_(180, 90); findMoon(); }
    else face_(0, 82);
    if (s.lock) engine.lock_stars(true);
    if (mode === 'star') tip();
    drawInfo();
    redraw();
  }
  /** 지금 보는 곳과 시각 */
  const view = () => ({ look: [...engine.look()], minute: s.minute });
  /** from에서 to까지의 k(0~1)만큼 간 곳을 본다 */
  function between([yaw, alt, fov], to, k) {
    const e = k * k * (3 - 2 * k), turned = ((to[0] - yaw + 540) % 360) - 180;
    engine.set_look(yaw + turned * e, alt + (to[1] - alt) * e, fov * (to[2] / fov) ** e);
    return e;
  }
  const arrive = (to) => { engine.set_look(...to); if (s.lock) engine.lock_stars(true); };
  /** from에서 지금 맞춰 둔 쪽까지 고개만 돌린다 */
  function swing(from) {
    const to = [...engine.look()], turned = Math.abs(((to[0] - from[0] + 540) % 360) - 180);
    if (s.lock) engine.lock_stars(false);
    return { time: 600 + turned * 7, move: (k) => between(from, to, k), land: () => arrive(to) };
  }
  /** from에서 지금 맞춰 둔 화면까지, 그 사이의 시각을 흘려보내며 고개를 돌린다 */
  function glide(from) {
    const to = view(), later = to.minute - from.minute;
    if (s.lock) engine.lock_stars(false);
    return {
      time: 1500 + Math.min(1300, Math.abs(later) * 1.6),
      move: (k) => {
        const m = from.minute + later * between(from.look, to.look, k);
        engine.set_sky_time(...ymd(), m);
        $('sky-clock').textContent = clock(m);
      },
      land: () => { applyTime(); arrive(to.look); },
    };
  }
  /** 처음 한 번만 */
  function tip() {
    try { if (localStorage.getItem('anysky3d-star')) return; localStorage.setItem('anysky3d-star', '1'); } catch { return; }
    toast('재생을 누르면 별이 지나간 길이 쌓입니다. 별을 누르면 그 별의 하루가 나옵니다.');
  }
  function bind() {
    $('sky-time').addEventListener('input', () => { if (s.playing) stop(); if (s.days != null) { s.days = null; s.from = +$('sky-time').value; makeLabels(); } s.minute = +$('sky-time').value; applyTime(); });
    $('sky-time').addEventListener('change', () => { if (state.mode === 'moon') makeMonth(); drawInfo(); redraw(); save(); });
    $('lines').addEventListener('click', () => { if (!state.ready) return; s.opt.constellations = !s.opt.constellations; applyOptions(); redraw(); save(); });
    $('sky-play').addEventListener('click', () => state.ready && play());
    $('trail').addEventListener('change', () => { const v = $('trail').value; s.opt.trail = v === 'play' ? v : +v; applyOptions(); applyTime(); drawInfo(); save(); });
    for (const b of document.querySelectorAll('[data-face]')) {
      b.addEventListener('click', () => { if (state.ready) look(() => face_(+b.dataset.face, 82)); });
    }
    for (const i of document.querySelectorAll('.date2')) i.addEventListener('change', () => { if (i.value && state.ready) { stop(); setDate(i.value); } });
    for (const i of document.querySelectorAll('.date2')) i.addEventListener('click', () => { try { i.showPicker(); } catch { /* 지원하지 않으면 글자로 고친다 */ } });
  }
  bind();
  let face = null;
  const stars = () => JSON.parse(engine.sky_labels()).filter((l) => l[1] === 'star' || l[1] === 'planet').map((l) => l[0]);
  return {
    enter, view, glide, swing, locked: () => s.lock, stop, setDate, placeLabels, drawBar,
    refresh: () => { applyDay(); },
    farState: (v) => { s.far = v; if (state.mode !== 'map' && s.info) applyDay(); },
    /** 하늘을 눌렀을 때: 가까운 별을 고르고, 빈 하늘이면 놓는다 */
    tap: (u, v) => {
      if (state.mode !== 'star') return;
      const had = !!s.report;
      if (engine.pick_star(u, v, 26 / $('gl').clientHeight) || had) { picked(); save(); }
    },
    north: () => look(() => { const l = engine.look(); engine.set_look(0, l[1], l[2]); }),
    /** 둘러본 뒤: 바라보는 쪽이 바뀌면 설명도 바꾼다 */
    looked: () => { if (state.mode === 'star' && face !== facing()) { face = facing(); drawLive(); } },
    hash: () => ({ t: Math.round(s.minute), look: [...engine.look()].map((v) => v.toFixed(1)).join(','), x: [s.target === 'set' && 'set', !s.opt.land && 'flat', !s.opt.air && 'vacuum', s.opt.paths && 'paths', s.opt.circles && 'circles', !s.opt.constellations && 'nolines', !s.big && 'small', !s.opt.dust && 'nodust', !s.opt.track && 'notrack', s.lock && 'lock', s.star && `st${stars().indexOf(s.star)}`, `tr${s.opt.trail}`].filter(Boolean).join('.') }),
    restore: (x) => {
      const f = new Set((x ?? '').split('.'));
      s.target = f.has('set') ? 'set' : 'rise';
      Object.assign(s.opt, { land: !f.has('flat'), air: !f.has('vacuum'), paths: f.has('paths'), circles: f.has('circles'), constellations: !f.has('nolines'), dust: !f.has('nodust'), track: !f.has('notrack') });
      s.lock = f.has('lock');
      const n = [...f].find((v) => /^st\d+$/.test(v));
      s.star = (n && stars()[+n.slice(2)]) || null;
      s.big = !f.has('small');
      const t = [...f].find((v) => /^tr\d+$/.test(v));
      if (t) s.opt.trail = Math.min(12, +t.slice(2));
    },
    caption: () => `${dayOf(state.date, s.minute)} ${clock(s.minute)}`,
  };
}
