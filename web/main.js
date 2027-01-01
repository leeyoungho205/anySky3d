import init, { Engine } from './engine/engine_web.js';
import { loadFar, loadTiles, searchPlace } from './tiles.js';
import { createSky } from './sky.js';
import { PLACES } from './places.js';
import { officialBuildings, searchOfficial, setVworldKey, vworldKey } from './vworld.js';
import { paintGround } from './ground.js';
import { bindGestures } from './gestures.js';
import { drawArc } from './suncurve.js';
import { renderCard } from './card.js';
import { dir8, h, hhmm } from './format.js';

const $ = (id) => document.getElementById(id);
const HOME = { lat: 37.69183, lon: 129.0331 }; // 정동진 바닷가
const RANGE = [270, 1200];
const HEAT = [480, 960];
const pad = (n) => String(n).padStart(2, '0');
const today = () => { const d = new Date(Date.now() + 9 * 3600e3); return d.toISOString().slice(0, 10); };

const state = {
  lat: HOME.lat, lon: HOME.lon, radius: 600,
  mode: 'sun', date: today(), minute: 840, heat: false,
  half: 900, labels: [], path: null, sun: [0, 0], ready: false,
};
let engine, sky, ground, job, playing = 0, queued = false, toastTimer;

// ---- 알림 ----
function toast(text) {
  $('toast').textContent = text;
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('toast').hidden = true; }, 5000);
}
function busy(text) {
  $('busy').hidden = !text;
  if (text) $('busy').lastElementChild.textContent = text;
}
/** 화면에 안내를 먼저 그린 뒤 무거운 계산을 한다 */
const paintFirst = () => new Promise((r) => requestAnimationFrame(() => setTimeout(r)));

const inSky = () => state.mode !== 'map';

// ---- 그리기 ----
function redraw() {
  if (queued || !state.ready) return;
  queued = true;
  requestAnimationFrame(() => { queued = false; engine.render(); if (inSky()) sky.placeLabels(); else placeLabels(); });
}
function resize() {
  const c = $('gl'), k = Math.min(devicePixelRatio || 1, 2);
  c.width = Math.round(c.clientWidth * k);
  c.height = Math.round(c.clientHeight * k);
  engine.resize(c.width, c.height, k);
  document.documentElement.style.setProperty('--dock-h', `${$('dock').offsetHeight}px`);
  if (inSky()) sky.drawBar(); else if (state.path) drawArc($('arc-svg'), state.path, state.minute, RANGE);
  redraw();
}
function placeLabels() {
  const box = $('labels'), W = box.clientWidth, H = box.clientHeight;
  const p = engine.project(state.labelPoints);
  const used = [];
  state.labels.forEach((l, i) => {
    const x = p[i * 3] * W, y = p[i * 3 + 1] * H;
    const [w, hgt] = l.size ??= [l.el.offsetWidth, l.el.offsetHeight];
    const r = [x - w / 2 - 4, y - hgt - 6, x + w / 2 + 4, y];
    const ok = p[i * 3 + 2] > 0 && r[0] > 0 && r[2] < W && r[1] > 60 && y < H - 40
      && !used.some((u) => r[0] < u[2] && r[2] > u[0] && r[1] < u[3] && r[3] > u[1]);
    l.el.style.visibility = ok ? 'visible' : 'hidden';
    if (ok) { used.push(r); l.el.style.transform = `translate(${r[0] + 4}px,${r[1]}px)`; }
  });
  const pin = $('pin'), q = state.pin && engine.project(state.pin);
  pin.hidden = !q || !q[2];
  if (q) pin.style.transform = `translate(${q[0] * W}px,${q[1] * H}px)`;
  const [yaw, pitch] = engine.camera();
  $('needle').style.transform = `rotate(${-yaw}deg)`;
  $('flat').setAttribute('aria-pressed', pitch > 85);
}
function paintSky() {
  const e = state.sun[1];
  const mix = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
  const stops = [[-6, [38, 50, 84], [88, 96, 128]], [2, [128, 146, 184], [250, 206, 160]], [14, [160, 194, 230], [240, 238, 230]], [40, [150, 192, 234], [232, 241, 249]]];
  let i = stops.findIndex((s) => e < s[0]);
  if (i === -1) i = stops.length;
  const a = stops[Math.max(0, i - 1)], b = stops[Math.min(stops.length - 1, i)];
  const t = a === b ? 0 : (e - a[0]) / (b[0] - a[0]);
  state.sky = [1, 2].map((k) => `rgb(${mix(a[k], b[k], t)})`);
  document.documentElement.style.setProperty('--sky-a', state.sky[0]);
  document.documentElement.style.setProperty('--sky-b', state.sky[1]);
}

// ---- 시각과 날짜 ----
function applyTime() {
  const [y, m, d] = state.date.split('-').map(Number);
  state.sun = engine.set_time(y, m, d, state.minute);
  $('time').value = state.minute;
  $('time').setAttribute('aria-valuetext', hhmm(state.minute));
  $('clock-time').textContent = hhmm(state.minute);
  $('clock-sun').textContent = state.sun[1] > 0 ? `${dir8(state.sun[0])}쪽 ${Math.round(state.sun[1])}°` : '해가 없음';
  if (state.path) drawArc($('arc-svg'), state.path, state.minute, RANGE);
  paintSky();
  redraw();
}
async function applyDate() {
  applyTime();
  state.path = JSON.parse(engine.sun_path());
  drawArc($('arc-svg'), state.path, state.minute, RANGE);
  $('date').value = state.date;
  markDay();
  if (state.heat) await computeHeat();
  refreshCard();
}
function markDay() {
  for (const b of document.querySelectorAll('[data-day]')) {
    const v = b.dataset.day === 'today' ? today() : `${state.date.slice(0, 4)}-${b.dataset.day}`;
    b.setAttribute('aria-pressed', v === state.date);
  }
}
async function computeHeat() {
  busy('일조 시간을 재는 중');
  await paintFirst();
  const r = JSON.parse(engine.compute_heat(...HEAT));
  busy('');
  const [, m, d] = state.date.split('-').map(Number);
  $('heat-note').replaceChildren(`${m}월 ${d}일 8~16시. 건물이 없는 땅의 `, h('b', {}, `${Math.round(r.sunny_share * 100)}%`), '에 해가 4시간 이상 듭니다.');
  redraw();
}
async function setHeat(on) {
  if (!state.ready) return;
  stop();
  state.heat = on;
  $('mode-shadow').setAttribute('aria-pressed', !on);
  $('mode-heat').setAttribute('aria-pressed', on);
  $('arc-box').hidden = on;
  $('legend').hidden = !on;
  if (on) await computeHeat();
  engine.set_modes(true, on);
  resize();
  refreshCard();
  saveHash();
}
function stop() {
  cancelAnimationFrame(playing);
  playing = 0;
  $('play').setAttribute('aria-label', '하루 재생');
  $('play').querySelector('path').setAttribute('d', 'M8 5.5v13l10.5-6.5z');
}
function play() {
  if (playing) { stop(); refreshCard(); saveHash(); return; }
  $('play').setAttribute('aria-label', '멈춤');
  $('play').querySelector('path').setAttribute('d', 'M7 5.5h3.5v13H7zM13.5 5.5H17v13h-3.5z');
  if (state.minute >= state.path.set - 5 || state.minute < state.path.rise) state.minute = state.path.rise + 5;
  let last = performance.now();
  const step = (t) => {
    state.minute += Math.min(100, t - last) * 0.06; // 1초에 1시간
    last = t;
    if (state.minute >= state.path.set) { state.minute = Math.floor(state.path.set); applyTime(); stop(); return; }
    applyTime();
    playing = requestAnimationFrame(step);
  };
  playing = requestAnimationFrame(step);
}

function pickDate(d) {
  if (inSky()) { sky.stop(); sky.setDate(d); markDay(); return; }
  state.date = d;
  applyDate();
  saveHash();
}

// ---- 고르기 ----
function closeCard() {
  engine.clear_selection();
  $('card').hidden = true;
  state.pin = null;
  redraw();
}
function showCard(json) {
  if (!json) { closeCard(); return; }
  state.pin = new Float64Array(JSON.parse(json).at);
  renderCard($('card'), JSON.parse(json), {
    minute: state.minute, heat: state.heat,
    close: closeCard,
    toWinter: () => { state.date = `${state.date.slice(0, 4)}-12-22`; applyDate(); saveHash(); },
    setFloors: async (n) => {
      engine.set_selected_height(n * 3.3);
      if (state.heat) await computeHeat();
      refreshCard();
      redraw();
    },
    recenter: (lat, lon) => go(lat, lon),
    skyHere: (x, z, roof) => {
      // 벽을 눌렀으면 건물 안쪽으로 조금 들어가 옥상에 선다
      const c = JSON.parse(json), a = c.building && roof ? (c.building.wall * Math.PI) / 180 : null;
      engine.stand_at(a == null ? x : x - Math.sin(a), a == null ? z : z + Math.cos(a));
      setMode('sun');
    },
  });
}
/** 고른 곳이 카드나 시간 막대에 가리면 지도를 옮겨 보이게 한다 */
function keepVisible(pos) {
  const W = $('gl').clientWidth, H = $('gl').clientHeight, card = $('card').getBoundingClientRect();
  const narrow = card.width > W * 0.6;
  const [u, v] = engine.project(pos);
  const x = u * W, y = v * H;
  const left = narrow ? 30 : card.right + 40, top = 90;
  const bottom = (narrow ? card.top : $('dock').getBoundingClientRect().top) - 30;
  const nx = Math.min(W - 70, Math.max(left, x)), ny = y > bottom || y < top ? (top + bottom) / 2 : y;
  if (nx !== x || ny !== y) engine.pan((nx - x) / H, (ny - y) / H);
}
const refreshCard = () => { if (state.ready && !$('card').hidden) showCard(engine.report()); };

// ---- 무엇을 볼지 ----
function showMode() {
  document.body.dataset.mode = state.mode;
  for (const b of document.querySelectorAll('[data-go]')) b.setAttribute('aria-pressed', String(b.dataset.go === state.mode));
}
async function setMode(mode, saved) {
  if (!state.ready) return;
  stop(); sky.stop();
  closeCard();
  state.mode = mode;
  showMode();
  if (inSky()) { sky.enter(mode, saved); markDay(); }
  else {
    engine.set_sky_mode(false);
    await applyDate();
    engine.set_modes(true, state.heat);
  }
  resize();
  saveHash();
}

// ---- 지역 만들기 ----
async function go(lat, lon, { radius = state.radius, camera, eye, saved } = {}) {
  if (!(lat > 32.5 && lat < 39 && lon > 124 && lon < 132.5)) {
    toast('지금은 한국 안에서만 볼 수 있습니다.');
    return false;
  }
  job?.abort();
  const mine = job = new AbortController();
  stop(); sky.stop();
  busy('지도 자료를 받는 중');
  try {
    const need = JSON.parse(engine.begin(lat, lon, radius));
    const warn = await loadTiles(engine, need, (a, b) => busy(`지도 자료를 받는 중 ${a}/${b}`), mine.signal, { tolerant: inSky() });
    const official = await useOfficial(lat, lon, radius, mine.signal);
    busy('3D로 세우는 중');
    await paintFirst();
    if (mine.signal.aborted) return false;
    const info = JSON.parse(engine.build());
    Object.assign(state, { lat, lon, radius, half: info.half, stats: info.stats, ready: true });
    ground = paintGround(engine, info.half, 2048);
    engine.set_ground(ground);
    state.labels = info.labels.map((l) => ({ ...l, el: h('span', { class: l.kind }, l.name) }));
    state.labelPoints = new Float64Array(info.labels.flatMap((l) => [l.x, l.y + 8, l.z]));
    $('labels').replaceChildren(...state.labels.map((l) => l.el));
    $('card').hidden = true;
    state.pin = null;
    if (camera) engine.set_camera(...camera);
    $('radius').value = radius;
    $('radius-out').textContent = `${radius * 2} m`;
    busy('');
    if (eye) engine.stand_at(...eye);
    sky.farState('loading');
    await setMode(state.mode, saved);
    loadFar(engine, mine.signal).then((lost) => {
      if (mine.signal.aborted) return;
      engine.build_far();
      sky.farState(lost ? 'lost' : 'ok');
      // 산에 가려 해 뜨는 때가 늦어졌으면 그때로 다시 맞춘다
      if (state.mode === 'sun' && !saved) sky.enter('sun');
      saveHash();
    });
    if (inSky()) { if (warn) toast(warn); return true; }
    if (official) toast(`건물 ${info.stats.buildings}채를 V-World 건축물대장 자료로 세웠습니다.`);
    else if (!info.stats.buildings) toast('이 구역에는 등록된 건물이 없습니다.');
    else if (warn) toast(warn);
    else if (info.stats.height_known / info.stats.buildings < 0.3) {
      toast(`건물 ${info.stats.buildings}채 가운데 높이가 등록된 것은 ${info.stats.height_known}채입니다. 나머지는 5 m로 세웠습니다.`);
    }
    return true;
  } catch (e) {
    if (mine.signal.aborted) return false;
    console.error(e);
    busy('');
    toast(`지도를 불러오지 못했습니다. 인터넷 연결을 확인해 주세요. (${e.message})`);
    return false;
  }
}

/** V-World 키가 있으면 건물을 건축물대장 높이로 바꾼다. 안 되면 OpenStreetMap 건물을 그대로 쓴다. */
async function useOfficial(lat, lon, radius, signal) {
  if (!vworldKey()) return false;
  const half = radius + 300, dy = half / 111000, dx = half / (111320 * Math.cos((lat * Math.PI) / 180));
  try {
    busy('건축물대장 자료를 받는 중');
    const list = await officialBuildings([lon - dx, lat - dy, lon + dx, lat + dy], signal);
    if (signal.aborted || !list.length) return false;
    const n = engine.add_official(JSON.stringify(list));
    vstate(`건물 ${n}채를 받았습니다.`);
    return n > 0;
  } catch (e) {
    if (!signal.aborted) vstate(`V-World에서 받지 못해 기본 건물 자료를 씁니다. (${e.message})`);
    return false;
  }
}
const vstate = (t) => { $('vstate').textContent = t; };

// ---- 주소에 상태 담기 ----
function saveHash() {
  if (!state.ready) return;
  if (inSky()) {
    const { t, look, x } = sky.hash(), e = engine.eye();
    const p = new URLSearchParams({ v: state.mode, at: `${state.lat.toFixed(5)},${state.lon.toFixed(5)}`, d: state.date, t, look, x });
    if (Math.hypot(e[0], e[1]) > 1) p.set('eye', `${Math.round(e[0])},${Math.round(e[1])}`);
    if (state.radius !== 600) p.set('r', state.radius);
    setHash(p);
    return;
  }
  const c = engine.camera();
  const p = new URLSearchParams({
    v: 'map', at: `${state.lat.toFixed(5)},${state.lon.toFixed(5)}`, r: state.radius, d: state.date, t: Math.round(state.minute),
    cam: [c[0].toFixed(1), c[1].toFixed(1), ...c.slice(2).map((v) => Math.round(v))].join(','),
  });
  if (state.heat) p.set('heat', '1');
  setHash(p);
}
function setHash(p) {
  try { history.replaceState(null, '', `#${p.toString().replaceAll('%2C', ',')}`); } catch { /* 미리보기 창 등에서는 주소를 바꿀 수 없다 */ }
}
function readHash() {
  const p = new URLSearchParams(location.hash.slice(1));
  const nums = (k, n) => { const v = (p.get(k) ?? '').split(',').map(Number); return v.length === n && v.every(Number.isFinite) && p.get(k) ? v : null; };
  const at = nums('at', 2), r = nums('r', 1), t = nums('t', 1), d = p.get('d');
  if (d && /^\d{4}-\d{2}-\d{2}$/.test(d) && !Number.isNaN(Date.parse(d))) state.date = d;
  // v가 없는 옛 링크는 동네 그림자 지도다
  const v = p.get('v') ?? (p.has('cam') ? 'map' : 'sun');
  state.mode = ['sun', 'moon', 'star', 'map'].includes(v) ? v : 'sun';
  sky.restore(p.get('x'));
  if (t && v === 'map') state.minute = Math.min(RANGE[1], Math.max(RANGE[0], t[0]));
  if (r) state.radius = Math.min(1000, Math.max(300, r[0]));
  return { at, eye: nums('eye', 2), saved: inSky() && (t || p.has('look')) ? { minute: t?.[0], look: nums('look', 3) } : undefined, camera: nums('cam', 5) ?? undefined, heat: p.get('heat') === '1' };
}

// ---- 저장 ----
function download(blob, name) {
  const a = h('a', { href: URL.createObjectURL(blob), download: name });
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 10000);
}
const fileName = (ext) => `anySky3d_${state.lat.toFixed(4)}_${state.lon.toFixed(4)}_${state.date}.${ext}`;
const toBlob = (c) => new Promise((r) => c.toBlob(r, 'image/png'));

async function saveGlb() {
  busy('GLB 파일을 만드는 중');
  await paintFirst();
  try {
    const png = new Uint8Array(await (await toBlob(ground)).arrayBuffer());
    download(new Blob([engine.export_glb(png)], { type: 'model/gltf-binary' }), fileName('glb'));
  } catch (e) { toast(`저장하지 못했습니다. (${e.message})`); }
  busy('');
}
async function savePng() {
  const src = $('gl'), c = h('canvas', { width: src.width, height: src.height }), g = c.getContext('2d');
  const sky = g.createLinearGradient(0, 0, 0, c.height * 0.7);
  sky.addColorStop(0, state.sky[0]); sky.addColorStop(1, state.sky[1]);
  g.fillStyle = sky;
  g.fillRect(0, 0, c.width, c.height);
  engine.render(); // 그린 직후에 복사해야 내용이 남아 있다
  g.drawImage(src, 0, 0);
  const k = c.width / src.clientWidth;
  g.font = `${12 * k}px sans-serif`;
  g.fillStyle = inSky() ? '#fff' : '#16284a';
  if (inSky()) { g.shadowColor = '#000'; g.shadowBlur = 4 * k; }
  g.fillText(`anySky3d ${inSky() ? sky.caption() : `${state.date} ${state.heat ? '8~16시 일조' : hhmm(state.minute)}`}  © OpenStreetMap contributors, OpenMapTiles, OpenFreeMap`, 12 * k, c.height - 12 * k);
  download(await toBlob(c), fileName('png'));
}
async function share() {
  saveHash();
  try { await navigator.clipboard.writeText(location.href); toast('링크를 복사했습니다. 지금 위치, 날짜, 시점이 그대로 열립니다.'); }
  catch { toast('복사하지 못했습니다. 주소창의 주소를 복사해 주세요.'); }
}

// ---- 연결 ----
function bind() {
  bindGestures($('gl'), {
    orbit: (a, b) => { if (inSky()) return; engine.orbit(a, b); redraw(); saveSoon(); },
    pan: (a, b) => { if (inSky()) { engine.drag_look(a, b); sky.looked(); } else engine.pan(a, b); redraw(); saveSoon(); },
    zoom: (f) => { if (inSky()) { const l = engine.look(); engine.set_look(l[0], l[1], l[2] * f); } else engine.zoom(f); redraw(); saveSoon(); },
    tap: (u, v) => {
      $('results').hidden = true;
      closeMenus();
      if (!state.ready || inSky()) return;
      const picked = engine.select_at(u, v);
      showCard(picked);
      if (picked) { keepVisible(state.pin); saveSoon(); }
      redraw();
    },
  });
  let timer;
  const saveSoon = () => { clearTimeout(timer); timer = setTimeout(saveHash, 400); };
  const closeMenus = (except) => document.querySelectorAll('details.menu[open]').forEach((d) => { if (d !== except) d.open = false; });
  document.querySelectorAll('details.menu').forEach((d) => d.addEventListener('toggle', () => d.open && closeMenus(d)));

  $('time').min = RANGE[0]; $('time').max = RANGE[1];
  $('time').addEventListener('input', () => { stop(); state.minute = +$('time').value; applyTime(); });
  $('time').addEventListener('change', () => { refreshCard(); saveHash(); });
  $('play').addEventListener('click', () => state.ready && play());
  $('date').addEventListener('change', () => { if ($('date').value && state.ready) pickDate($('date').value); });
  for (const b of document.querySelectorAll('[data-day]')) {
    b.addEventListener('click', () => {
      if (!state.ready) return;
      pickDate(b.dataset.day === 'today' ? today() : `${state.date.slice(0, 4)}-${b.dataset.day}`);
    });
  }
  $('mode-shadow').addEventListener('click', () => setHeat(false));
  $('mode-heat').addEventListener('click', () => setHeat(true));
  for (const b of document.querySelectorAll('[data-go]')) b.addEventListener('click', () => { if (b.dataset.go !== state.mode) setMode(b.dataset.go); });
  $('north').addEventListener('click', () => { if (inSky()) { const l = engine.look(); engine.set_look(0, l[1], l[2]); sky.looked(); redraw(); saveHash(); return; } const c = engine.camera(); engine.set_camera(0, c[1], c[2], c[3], c[4]); redraw(); saveHash(); });
  let tilt = 42;
  $('flat').addEventListener('click', () => {
    const c = engine.camera();
    if (c[1] <= 85) tilt = c[1];
    engine.set_camera(c[0], c[1] > 85 ? tilt : 90, c[2], c[3], c[4]);
    redraw(); saveHash();
  });
  $('radius').addEventListener('input', () => { $('radius-out').textContent = `${$('radius').value * 2} m`; });
  $('radius').addEventListener('change', () => go(state.lat, state.lon, { radius: +$('radius').value }));
  $('save-glb').addEventListener('click', () => { closeMenus(); if (state.ready) saveGlb(); });
  $('save-png').addEventListener('click', () => { closeMenus(); if (state.ready) savePng(); });
  $('share').addEventListener('click', () => { closeMenus(); share(); });

  // 빈 칸을 누르면 추천 장소를 보여 준다
  $('q').addEventListener('focus', () => {
    if ($('q').value.trim()) return;
    $('results').replaceChildren(...PLACES.flatMap(([title, list]) => [h('li', { class: 'head' }, title),
      ...list.map(([name, detail, lat, lon]) => h('li', {}, h('button', { type: 'button', onclick: () => { $('results').hidden = true; $('q').value = name; go(lat, lon); } }, name, h('small', {}, detail))))]));
    $('results').hidden = false;
  });
  document.addEventListener('pointerdown', (e) => { if (!$('top').contains(e.target)) $('results').hidden = true; });
  $('vkey').value = vworldKey();
  $('vworld').addEventListener('submit', (e) => { e.preventDefault(); setVworldKey($('vkey').value.trim()); vstate(vworldKey() ? '받는 중입니다.' : ''); go(state.lat, state.lon); });
  $('vclear').addEventListener('click', () => { $('vkey').value = ''; setVworldKey(''); vstate('키를 지웠습니다.'); });
  $('search').addEventListener('submit', async (e) => {
    e.preventDefault();
    const q = $('q').value.trim(), list = $('results');
    if (!q) return;
    list.hidden = false;
    list.replaceChildren(h('p', {}, '찾는 중'));
    try {
      let found = [];
      if (vworldKey()) found = await searchOfficial(q).catch(() => []);
      if (!found.length) found = await searchPlace(q);
      list.replaceChildren(...found.map((r) => h('li', {}, h('button', { type: 'button', onclick: () => { list.hidden = true; go(r.lat, r.lon); } }, r.name, h('small', {}, r.detail)))));
      if (!found.length) list.replaceChildren(h('p', {}, '찾지 못했습니다. 동 이름이나 역 이름으로 다시 찾아보세요.'));
    } catch (e) {
      const why = e.message === 'FILE' ? '파일로 바로 열면 이름 검색은 쓸 수 없습니다.' : '검색 서버에 연결하지 못했습니다.';
      list.replaceChildren(h('p', {}, `${why} "37.5665, 126.9780"처럼 좌표를 넣으면 됩니다.`));
    }
  });
  $('locate').addEventListener('click', () => {
    if (!navigator.geolocation) { toast('이 브라우저에서는 현재 위치를 쓸 수 없습니다.'); return; }
    navigator.geolocation.getCurrentPosition((p) => go(p.coords.latitude, p.coords.longitude),
      () => toast('현재 위치를 알 수 없습니다. 브라우저의 위치 권한을 확인해 주세요.'), { timeout: 10000 });
  });
  addEventListener('keydown', (e) => { if (e.key === 'Escape') { $('results').hidden = true; closeMenus(); if (state.ready && !$('card').hidden) closeCard(); } });
  new ResizeObserver(resize).observe($('stage'));
  $('gl').addEventListener('webglcontextlost', (e) => { e.preventDefault(); state.ready = false; stop(); toast('그래픽 장치 연결이 끊겼습니다. 새로고침해 주세요.'); });
}

async function start() {
  try {
    await init({ module_or_path: globalThis.BYEOT_WASM ? Uint8Array.from(atob(globalThis.BYEOT_WASM), (c) => c.charCodeAt(0)) : undefined });
    engine = new Engine($('gl'), matchMedia('(pointer: coarse)').matches ? 2048 : 4096);
    sky = createSky({ engine, state, redraw, save: saveHash, toast });
  } catch (e) {
    console.error(e);
    toast(`3D 화면을 시작하지 못했습니다. ${e.message ?? e}`);
    return;
  }
  bind();
  $('info').open = matchMedia('(min-width:761px)').matches;
  const saved = readHash();
  showMode();
  const ok = saved.at
    ? await go(saved.at[0], saved.at[1], { camera: saved.camera, eye: saved.eye, saved: saved.saved })
    : await go(HOME.lat, HOME.lon, { saved: saved.saved });
  if (!ok && saved.at) await go(HOME.lat, HOME.lon, { radius: 600 });
  if (saved.heat && !inSky()) await setHeat(true);
}
start();
