// 하늘 보기: 해돋이, 달 모양, 별의 일주 운동
import { dir16, h, hhmm, span } from './format.js';
import { moonIcon, orbitDiagram } from './moon.js';
import { drawSkyBar } from './skyline.js';

const $ = (id) => document.getElementById(id);
const clock = (m) => hhmm(((Math.round(m) % 1440) + 1440) % 1440);
const addDays = (date, n) => new Date(Date.parse(`${date}T00:00Z`) + n * 864e5).toISOString().slice(0, 10);
const md = (date) => { const [, m, d] = date.split('-').map(Number); return `${m}월 ${d}일`; };
const dayOf = (date, m) => addDays(date, Math.floor(m / 1440));
const ICON = { play: 'M8 5.5v13l10.5-6.5z', stop: 'M7 5.5h3.5v13H7zM13.5 5.5H17v13h-3.5z' };
const FACING = {
  0: ['북쪽 하늘', '별들이 북극성을 가운데 두고 시계 반대 방향으로 돕니다.'],
  90: ['동쪽 하늘', '별들이 지평선에서 오른쪽 위로 비스듬히 떠오릅니다.'],
  180: ['남쪽 하늘', '별들이 왼쪽(동)에서 오른쪽(서)으로 활 모양을 그리며 지나갑니다.'],
  270: ['서쪽 하늘', '별들이 오른쪽 아래로 비스듬히 집니다.'],
};

export function createSky({ engine, state, redraw, save, toast }) {
  const s = {
    minute: null, info: null, month: [], now: null, target: 'rise', big: true, ghosts: true,
    opt: { land: true, air: true, constellations: true, trail: 2, moon: 1, paths: false, circles: false },
    range: [0, 1440], labels: [], ghostEls: [], far: 'none', playing: 0,
  };
  const ymd = () => state.date.split('-').map(Number);

  // ---- 계산 ----
  function applyOptions() {
    const m = state.mode;
    engine.set_sky_options(JSON.stringify({
      land: s.opt.land, air: s.opt.air,
      constellations: m === 'star' && s.opt.constellations, trail: m === 'star' ? s.opt.trail : 0,
      moon: m === 'moon' && s.big ? 8 : 1, paths: m === 'sun' && s.opt.paths, circles: m === 'star' && s.opt.circles,
    }));
    makeLabels();
  }
  function applyTime() {
    s.now = engine.set_sky_time(...ymd(), s.minute);
    $('sky-time').value = s.minute;
    $('sky-time').setAttribute('aria-valuetext', `${md(dayOf(state.date, s.minute))} ${clock(s.minute)}`);
    $('sky-clock').textContent = clock(s.minute);
    $('sky-day').textContent = dayOf(state.date, s.minute).split('-').map(Number).join('. ');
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
    $('sky-labels').replaceChildren(...s.labels.map((l) => l.el), ...ghosts);
  }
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
        const below = kind === 'moon' ? moonR + 4 : 7;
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
          h('button', { type: 'button', 'aria-pressed': String(s.target === k), onclick: () => { s.target = k; enter('sun'); save(); } }, t))),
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
        opt('paths', `계절마다 해가 ${rise ? '뜨는' : '지는'} 곳`), opt('land', '산과 건물'));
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
      const f = FACING[facing()];
      head(f[0], `북극성 높이 ${s.info.lat.toFixed(1)}°`);
      const night = s.now[6] > 2;
      body.replaceChildren(
        h('p', { class: 'say' }, f[1]),
        !night ? h('p', { class: 'say' }, `지금은 하늘이 밝아 별이 보이지 않습니다.${e.dusk[2] ? ` ${clock(e.dusk[2])}부터 잘 보입니다.` : ''}`) : '',
        facts([['한 시간에 도는 각도', '15°'], ['그려진 궤적', s.now[9] >= 1 ? span(Math.round(s.now[9])) : '없음'], ['이곳의 위도', `${s.info.lat.toFixed(2)}°`]]),
        h('p', { class: 'note' }, '북극성의 높이는 그곳의 위도와 거의 같습니다.'),
        opt('constellations', '별자리'), opt('circles', '천구의 적도(파랑)와 황도(노랑)'), opt('air', '대기를 걷어 낮에도 별 보기', true), opt('land', '산과 건물'));
    }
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
    face_(s.now[2], 60);
    const l = engine.look();
    // 높이 뜬 달은 올려다본다
    if (s.now[3] > l[1] + 18) engine.set_look(l[0], s.now[3] - 12, l[2]);
    redraw();
  }

  // ---- 재생 ----
  function stop() {
    cancelAnimationFrame(s.playing); clearTimeout(s.playing);
    const was = s.playing;
    s.playing = 0;
    $('sky-play').querySelector('path').setAttribute('d', ICON.play);
    $('sky-play').setAttribute('aria-label', '재생');
    if (was) { s.minute = Math.round(s.minute); drawInfo(); save(); }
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
    const rate = state.mode === 'sun' ? 0.004 : 0.02; // 1초에 4분, 20분
    if (s.minute >= s.range[1] - 1) s.minute = state.mode === 'sun' ? s.range[0] : Math.max(s.range[0], s.info.events.sunset?.minute ?? s.range[0]);
    let last = performance.now(), slow = last;
    const step = (t) => {
      s.minute = Math.min(s.range[1], s.minute + Math.min(100, t - last) * rate);
      last = t;
      applyTime();
      if (state.mode === 'star' && t - slow > 500) { slow = t; drawInfo(); }
      if (s.minute >= s.range[1]) { stop(); return; }
      s.playing = requestAnimationFrame(step);
    };
    s.playing = requestAnimationFrame(step);
  }

  // ---- 바깥에서 부르는 것 ----
  function setDate(d) { state.date = d; applyDay(); if (state.mode === 'moon') findMoon(); save(); }
  /** 모드에 들어가며 잘 보이는 시각과 방향으로 맞춘다 */
  function enter(mode, saved) {
    stop();
    state.mode = mode;
    engine.set_sky_mode(true);
    s.info = null;
    if (saved?.minute != null) s.minute = saved.minute;
    else s.minute = { sun: null, moon: 1170, star: 1290 }[mode];
    $('trail').value = s.opt.trail;
    applyDay({ keep: false });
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
    drawInfo();
    redraw();
  }
  function bind() {
    $('sky-time').addEventListener('input', () => { if (s.playing) stop(); s.minute = +$('sky-time').value; applyTime(); });
    $('sky-time').addEventListener('change', () => { if (state.mode === 'moon') makeMonth(); drawInfo(); redraw(); save(); });
    $('sky-play').addEventListener('click', () => state.ready && play());
    $('trail').addEventListener('change', () => { s.opt.trail = +$('trail').value; applyOptions(); applyTime(); drawInfo(); save(); });
    for (const b of document.querySelectorAll('[data-face]')) {
      b.addEventListener('click', () => { const f = +b.dataset.face; face_(f, 82); drawInfo(); redraw(); save(); });
    }
    for (const i of document.querySelectorAll('.date2')) i.addEventListener('change', () => { if (i.value && state.ready) { stop(); setDate(i.value); } });
    for (const i of document.querySelectorAll('.date2')) i.addEventListener('click', () => { try { i.showPicker(); } catch { /* 지원하지 않으면 글자로 고친다 */ } });
  }
  bind();
  let face = null;
  return {
    enter, stop, setDate, placeLabels, drawBar,
    refresh: () => { applyDay(); },
    farState: (v) => { s.far = v; if (state.mode !== 'map' && s.info) applyDay(); },
    /** 둘러본 뒤: 바라보는 쪽이 바뀌면 설명도 바꾼다 */
    looked: () => { if (state.mode === 'star' && face !== facing()) { face = facing(); drawInfo(); } },
    hash: () => ({ t: Math.round(s.minute), look: [...engine.look()].map((v) => v.toFixed(1)).join(','), x: [s.target === 'set' && 'set', !s.opt.land && 'flat', !s.opt.air && 'vacuum', s.opt.paths && 'paths', s.opt.circles && 'circles', !s.opt.constellations && 'nolines', !s.big && 'small', `tr${s.opt.trail}`].filter(Boolean).join('.') }),
    restore: (x) => {
      const f = new Set((x ?? '').split('.'));
      s.target = f.has('set') ? 'set' : 'rise';
      Object.assign(s.opt, { land: !f.has('flat'), air: !f.has('vacuum'), paths: f.has('paths'), circles: f.has('circles'), constellations: !f.has('nolines') });
      s.big = !f.has('small');
      const t = [...f].find((v) => /^tr\d+$/.test(v));
      if (t) s.opt.trail = Math.min(12, +t.slice(2));
    },
    caption: () => `${dayOf(state.date, s.minute)} ${clock(s.minute)}`,
  };
}
