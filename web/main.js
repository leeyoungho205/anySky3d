import init, { Engine } from './engine/engine_web.js';
import { fillTiles, loadFar, loadTiles, searchPlace } from './tiles.js';
import { createStream } from './stream.js';
import { createSky } from './sky.js';
import { PLACES } from './places.js';
import { officialBuildings, searchOfficial, setVworldKey, vworldKey } from './vworld.js';
import { aboutKey, askAbout, forget } from './building.js';
import { osmAround } from './osm.js';
import { kakaoKey, loadKakao, setKakaoKey } from './kakao.js';
import { calm, createFlight } from './flight.js';
import { createDock } from './dock.js';
import { seasonDay } from './season.js';
import { paintGround } from './ground.js';
import { photoWidth } from './photo.js';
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
  mode: 'sun', date: today(), minute: 840, heat: false, photo: true,
  // 지도 뒤의 하늘빛. 지도를 열기 전에도 화면을 옮겨 그릴 수 있게 처음부터 둔다
  sky: ['#a9c8ea', '#e9f1f9'],
  half: 900, labels: [], path: null, sun: [0, 0], ready: false,
};
let engine, sky, stream, flight, dock, ground, job, following, hands, playing = 0, queued = false, toastTimer;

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
  requestAnimationFrame(() => { queued = false; if (!flight.on) draw(); });
}
/** 한 장면을 바로 그린다. away: 지도와 하늘 사이를 나는 중이면 서는 자리까지의 거리(m) */
function draw(away) {
  engine.render();
  if (inSky() && !document.body.dataset.fly) sky.placeLabels(); else placeLabels(away);
}
/** 지금 화면을 배경까지 그대로 canvas에 옮긴다 */
function copyView(c) {
  const src = $('gl'), g = c.getContext('2d');
  c.width = src.width; c.height = src.height;
  const back = g.createLinearGradient(0, 0, 0, c.height * 0.7);
  back.addColorStop(0, state.sky[0]); back.addColorStop(1, state.sky[1]);
  g.fillStyle = back;
  g.fillRect(0, 0, c.width, c.height);
  engine.render(); // 그린 직후에 복사해야 내용이 남아 있다
  g.drawImage(src, 0, 0);
  return g;
}
function resize() {
  const c = $('gl'), k = Math.min(devicePixelRatio || 1, 2);
  c.width = Math.round(c.clientWidth * k);
  c.height = Math.round(c.clientHeight * k);
  engine.resize(c.width, c.height, k);
  document.documentElement.style.setProperty('--dock-h', `${dock.height()}px`);
  if (inSky()) sky.drawBar(); else if (state.path) drawArc($('arc-svg'), state.path, state.minute, RANGE);
  redraw();
}
function placeLabels(away = Infinity) {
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
  // 하늘을 보는 자리
  const spot = $('spot'), at = state.spot && away > 25 ? engine.project(state.spot) : null;
  spot.hidden = !at?.[2];
  if (at) spot.style.transform = `translate(${at[0] * W}px,${at[1] * H}px)`;
  const [yaw, pitch] = engine.view_heading();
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
/** 단추의 날짜: 오늘이거나, 보고 있는 해의 절기 */
const dayFor = (name) => (name === 'today' ? today() : seasonDay(+state.date.slice(0, 4), name));
function markDay() {
  for (const b of document.querySelectorAll('[data-day]')) {
    b.setAttribute('aria-pressed', dayFor(b.dataset.day) === state.date);
  }
}
async function computeHeat({ quiet = false } = {}) {
  if (!quiet) { busy('일조 시간을 재는 중'); await paintFirst(); }
  const r = JSON.parse(engine.compute_heat(...HEAT));
  if (!quiet) busy('');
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
  const r = JSON.parse(json);
  state.pin = new Float64Array(r.at);
  state.building = r.building ? aboutKey(r.building) : null;
  renderCard($('card'), r, {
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
      state.went = null;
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
  if (nx !== x || ny !== y) { engine.pan((nx - x) / H, (ny - y) / H); stream.update(); }
}
/** 동네 지도에 머무르면 그 구역의 건물 이름을 미리 받아 둔다. 일주일 안에 받은 곳은 다시 묻지 않는다 */
let scouting;
function scout() {
  clearTimeout(scouting);
  scouting = setTimeout(() => { if (state.ready && !inSky() && navigator.onLine) osmAround([state.lat, state.lon]).catch(() => {}); }, 2500);
}
/** 누른 건물의 이름을 인터넷에서 찾는다. 그 사이에 다른 건물을 골랐으면 카드를 건드리지 않는다 */
function whoIs(json) {
  const b = json && JSON.parse(json).building;
  if (b) askAbout(b, () => { if (state.building === aboutKey(b)) refreshCard(); });
}
const refreshCard = () => { if (state.ready && !$('card').hidden) showCard(engine.report()); };

// ---- 무엇을 볼지 ----
function showMode() {
  document.body.dataset.mode = state.mode;
  for (const b of document.querySelectorAll('[data-go]')) b.setAttribute('aria-pressed', String(b.dataset.go === state.mode));
}
/** 지도와 하늘을 오갈 때 서는 자리를 가리키는 말. 지도에 닿은 뒤에는 잠깐 남는다 */
let spotting;
function spot(text) {
  clearTimeout(spotting);
  if (text) {
    const [x, z, , y] = engine.eye();
    state.spot = new Float64Array([x, y, z]);
    $('spot').lastElementChild.textContent = text;
  } else spotting = setTimeout(() => { state.spot = null; $('spot').hidden = true; }, inSky() ? 0 : 5000);
}
/** 하늘 화면을 change로 바꾸되, 보던 곳과 시각에서 이어지게 한다 */
async function turnSky(change) {
  flight.skip();
  sky.stop();
  if (calm()) { change(); return; }
  const from = sky.view();
  flight.freeze();
  change();
  await flight.turn(sky.glide(from));
}
/** 시각은 그대로 두고 고개만 change가 정한 쪽으로 돌린다. 재생 중이면 재생은 이어진다 */
let swinging = 0;
async function turnHead(change) {
  if (swinging) flight.cut(); else flight.skip();
  const from = [...engine.look()];
  change();
  if (!calm()) {
    if (sky.locked()) flight.freeze();
    swinging++;
    try { await flight.turn(sky.swing(from)); } finally { swinging--; }
    if (swinging) return; // 돌아가는 중에 다른 쪽을 골랐다
  }
  redraw();
}
async function setMode(mode, saved) {
  if (!state.ready) return;
  flight.skip();
  stop(); sky.stop(); walk(0);
  closeCard();
  const was = inSky(), fly = was !== (mode !== 'map') && !saved && !calm();
  if (fly && was) flight.freeze();
  state.mode = mode;
  showMode();
  // 지도를 끌어 옮겼으면 그곳에 서고, 걸어서 옮겼으면 지도도 그곳을 보여 준다
  if (!was && inSky() && state.went === 'map') { const c = engine.camera(); engine.stand_at(c[3], c[4]); }
  // 하늘에서 지도로 가면 서 있던 자리를 가운데 두고, 보던 쪽이 그대로 위가 된다
  if (was && !inSky()) { const c = engine.camera(), e = engine.eye(); engine.set_camera(engine.look()[0], c[1], c[2], e[0], e[1]); }
  if (was !== inSky()) state.went = null;
  let turning;
  if (inSky()) {
    if (was && !saved) turning = turnSky(() => sky.enter(mode)); else sky.enter(mode, saved);
    markDay();
  } else {
    engine.set_sky_mode(false);
    scout();
    await applyDate();
    engine.set_modes(true, state.heat);
  }
  resize();
  if (turning) { await turning; if (state.mode !== mode) return; }
  if (fly) {
    spot(inSky() ? '여기에 서서 봅니다' : '여기서 보았습니다');
    await flight.run(inSky());
    if (state.mode !== mode) return;
    spot();
  }
  saveHash();
  moved();
}

// ---- 지역 만들기 ----
const inKorea = (lat, lon) => lat > 32.5 && lat < 39 && lon > 124 && lon < 132.5;
async function go(lat, lon, { radius = state.radius, camera, eye, saved } = {}) {
  if (!inKorea(lat, lon)) {
    toast('지금은 한국 안에서만 볼 수 있습니다.');
    return false;
  }
  job?.abort(); following?.abort();
  flight.skip();
  const mine = job = new AbortController();
  stop(); sky.stop(); walk(0);
  busy('지도 자료를 받는 중');
  try {
    const data = await collect(lat, lon, radius, mine.signal, { tolerant: inSky(), say: busy });
    busy('3D로 세우는 중');
    await paintFirst();
    if (mine.signal.aborted) return false;
    const info = assemble(lat, lon, radius, data, false), { warn, official } = data;
    $('card').hidden = true;
    state.pin = null;
    if (camera) engine.set_camera(...camera);
    $('radius').value = radius;
    $('radius-out').textContent = `${radius * 2} m`;
    busy('');
    if (eye) engine.stand_at(...eye);
    sky.farState('loading');
    await setMode(state.mode, saved);
    state.went = null;
    loadFar(engine, mine.signal).then((lost) => {
      if (mine.signal.aborted) return;
      engine.build_far();
      sky.farState(lost ? 'lost' : 'ok');
      // 산에 가려 해 뜨는 때가 늦어졌으면 그때로 다시 맞춘다
      if (state.mode === 'sun' && !saved) sky.enter('sun');
      saveHash();
    });
    if (inSky()) { if (warn) toast(warn); else hint(); return true; }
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

/** 그 자리의 정밀한 장면에 필요한 자료를 모두 받는다 */
async function collect(lat, lon, radius, signal, { tolerant = false, say } = {}) {
  const need = JSON.parse(engine.begin(lat, lon, radius));
  const data = await loadTiles(need, (a, b) => say?.(`지도 자료를 받는 중 ${a}/${b}`), signal, { tolerant });
  return { ...data, official: await getOfficial(lat, lon, radius, signal, say) };
}
/** 받은 자료로 장면을 바꾼다. keep이면 보던 자리와 방향은 그대로다 */
function assemble(lat, lon, radius, data, keep) {
  engine.begin(lat, lon, radius);
  fillTiles(engine, data);
  if (data.official) {
    try { vstate(`건물 ${engine.add_official(data.official)}채를 받았습니다.`); } catch (e) { data.official = null; vstate(`V-World 자료를 읽지 못해 기본 건물 자료를 씁니다. (${e.message})`); }
  }
  const info = JSON.parse(engine.build(keep));
  state.spot = null;
  Object.assign(state, { lat, lon, radius, half: info.half, stats: info.stats, ready: true });
  scout();
  ground = paintGround(engine, info.half, 2048);
  if (data.photo) { engine.set_ground(data.photo, true); data.photo.close?.(); } else { engine.set_ground(ground, false); dress(); }
  state.labels = info.labels.map((l) => ({ ...l, el: h('span', { class: l.kind }, l.name) }));
  state.labelPoints = new Float64Array(info.labels.flatMap((l) => [l.x, l.y + 8, l.z]));
  $('labels').replaceChildren(...state.labels.map((l) => l.el));
  return info;
}

// ---- 위성사진 ----
const MAX = 2900;
/** 정밀한 장면이 덮는 곳 전체의 위성사진 */
function scenePhoto(lat, lon, half) {
  const n = 2 ** 14, rad = (v) => (v * Math.PI) / 180, s = Math.sin(rad(lat)), w = Math.sqrt(1 - 0.00669437999014 * s * s);
  // 엔진의 Frame과 같은 식으로 미터를 경위도로
  const dLon = half / ((6378137 / w) * Math.cos(rad(lat)) * (Math.PI / 180)), dLat = half / (((6378137 * (1 - 0.00669437999014)) / w ** 3) * (Math.PI / 180));
  const x = (v) => ((v + 180) / 360) * n, y = (v) => ((1 - Math.asinh(Math.tan(rad(v))) / Math.PI) / 2) * n;
  const box = [x(lon - dLon), y(lat + dLat), x(lon + dLon), y(lat - dLat)];
  let z = 18;
  while (photoWidth(box, z) > MAX) z--;
  return stream.photo(box, z);
}
const photoSources = () => (!state.photo ? [] : [
  vworldKey() && { url: `https://api.vworld.kr/req/wmts/1.0.0/${encodeURIComponent(vworldKey())}/Satellite/{z}/{y}/{x}.jpeg`, max: 18, name: '국토교통부 V-World' },
  { url: 'https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}?blankTile=false', max: 18, name: 'Powered by Esri: Esri, Vantor, Earthstar Geographics, GIS User Community' },
].filter(Boolean));
/** 그린 지면을 먼저 보여 주고 사진이 오면 갈아 끼운다 */
async function dress() {
  const at = [state.lat, state.lon, state.half], img = await scenePhoto(...at);
  if (!img) return;
  if (state.photo && at.join() === [state.lat, state.lon, state.half].join()) { engine.set_ground(img, true); redraw(); }
  img.close?.();
}
function setPhoto(on) {
  state.photo = on;
  try { localStorage.setItem('anysky3d-photo', on ? '1' : '0'); } catch { /* 저장이 막힌 곳 */ }
  $('photo').setAttribute('aria-pressed', on);
  $('credit-photo').hidden = !on;
  if (!state.ready) return;
  stream.reset(); // 전에 못 받은 서버도 다시 물어보게 먼저 부른다
  if (on) dress(); else engine.set_ground(ground, false);
  redraw();
}

// ---- 이어지는 지도 ----
// 둘레 조각(stream)이 먼저 보이고, 손을 떼면 그림자와 건물 정보를 맡는 정밀한 장면이 그 자리로 따라온다.
let lastMove = 0, lastAsk = 0, settling;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

/** 지도를 끌거나 걸을 때마다 부른다 */
function moved() {
  lastMove = performance.now();
  if (lastMove - lastAsk > 150) { lastAsk = lastMove; stream.update(); }
  clearTimeout(settling);
  settling = setTimeout(settle, 280);
}
async function settle() {
  if (!state.ready) return;
  if (hands.held() || walking.dir || flight.on) { settling = setTimeout(settle, 200); return; }
  stream.update();
  const [lat, lon, off] = engine.drift();
  if (off > state.radius * 0.35) { if (await follow(lat, lon)) return; }
  if (inSky() && state.walked) { state.walked = false; engine.settle(); sky.refresh(); redraw(); }
  saveHash();
}
/** 정밀한 장면을 그 자리로 옮긴다. 보던 화면은 그대로 이어진다. */
async function follow(lat, lon, { now = false } = {}) {
  if (following || (job && !state.ready) || !inKorea(lat, lon)) return false;
  const mine = following = new AbortController();
  try {
    // 이미 사진이 깔린 곳을 옮길 때는 새 사진까지 기다렸다 한꺼번에 바꿔야 깜빡이지 않는다
    const late = wait(4000).then(() => null), shot = scenePhoto(lat, lon, state.half);
    const data = await collect(lat, lon, state.radius, mine.signal);
    data.photo = await Promise.race([shot, late]);
    // 지형을 못 받은 채로 바꾸면 땅이 갑자기 꺼진다
    if (data.flat) throw new Error('지형 없음');
    while (!now && !mine.signal.aborted && (hands.held() || flight.on || performance.now() - lastMove < 250)) await wait(60);
    if (mine.signal.aborted) return false;
    assemble(lat, lon, state.radius, data, true);
    state.lost = false;
    if (inSky()) {
      state.walked = false;
      engine.settle();
      sky.refresh();
    } else {
      const [y, m, d] = state.date.split('-').map(Number);
      state.sun = engine.set_time(y, m, d, state.minute);
      state.path = JSON.parse(engine.sun_path());
      drawArc($('arc-svg'), state.path, state.minute, RANGE);
      if (state.heat) computeHeat({ quiet: true });
      refreshCard();
    }
    redraw();
    saveHash();
    if (engine.drift()[3] > 3000) farAgain();
  } catch (e) {
    if (mine.signal.aborted) return false;
    console.warn(e);
    if (!state.lost) toast('이 앞의 지도를 받지 못했습니다. 인터넷에 연결되면 이어집니다.');
    state.lost = true;
    return false;
  } finally { if (following === mine) following = null; }
  // 만드는 사이에 더 갔으면 한 번 더 따라간다
  if (!now && engine.drift()[2] > state.radius * 0.35) moved();
  return true;
}
/** 멀리 걸어왔으면 먼 산도 이 자리 기준으로 다시 세운다 */
async function farAgain() {
  const mine = job;
  const lost = await loadFar(engine, mine.signal);
  if (mine.signal.aborted || lost) return;
  engine.build_far();
  sky.farState('ok');
  redraw();
}

// ---- 걷기 (하늘 보기) ----
const walking = { dir: 0, since: 0, last: 0, frame: 0 };
function walk(dir) {
  if (walking.dir === dir) return;
  walking.dir = dir;
  cancelAnimationFrame(walking.frame);
  if (!dir || !state.ready || !inSky()) { walking.dir = 0; return; }
  walking.since = walking.last = performance.now();
  const step = (t) => {
    const dt = Math.min(0.5, Math.max(0, t - walking.last) / 1000);
    walking.last = t;
    // 걷는 빠르기에서 시작해 점점 빨라진다 (초속 4 → 25 m)
    const v = Math.min(25, 4 + Math.max(0, t - walking.since) / 120);
    if (engine.walk(walking.dir * v * dt, 0)) went();
    walking.frame = requestAnimationFrame(step);
  };
  walking.frame = requestAnimationFrame(step);
}
function went() {
  state.went = 'sky'; state.walked = true;
  try { localStorage.setItem('anysky3d-walked', '1'); } catch { /* 저장이 막힌 곳 */ }
  redraw(); moved();
  // 정밀한 장면의 끝이 가까우면 걷는 중에도 옮긴다. 벽에 막히는지는 그 안에서만 안다
  const [lat, lon, off] = engine.drift();
  if (off > state.radius * 0.7) follow(lat, lon, { now: true });
}
/** 누른 땅으로 미끄러지듯 간다 */
function glide(lat, lon, x, z, dist) {
  const [x0, z0] = engine.eye(), T = Math.min(1400, 450 + dist * 2.5), t0 = performance.now(), mine = state.half;
  const [la, lo] = [state.lat, state.lon];
  const step = (t) => {
    // 가는 사이에 장면이 바뀌면 좌표의 뜻이 달라지므로 그만둔다
    if (!inSky() || mine !== state.half || la !== state.lat || lo !== state.lon) return;
    const k = Math.min(1, Math.max(0, t - t0) / T), s = k * k * (3 - 2 * k);
    if (!engine.glide_to(x0 + (x - x0) * s, z0 + (z - z0) * s, k < 1 ? s * 0.3 : 1)) return;
    state.went = 'sky'; state.walked = true;
    redraw();
    if (k < 1) { lastMove = t; requestAnimationFrame(step); } else went();
  };
  requestAnimationFrame(step);
}

/** V-World 키가 있으면 건축물대장 높이가 든 건물 목록을 받는다. 안 되면 OpenStreetMap 건물을 그대로 쓴다. */
async function getOfficial(lat, lon, radius, signal, say) {
  if (!vworldKey()) return null;
  const half = radius + 300, dy = half / 111000, dx = half / (111320 * Math.cos((lat * Math.PI) / 180));
  try {
    say?.('건축물대장 자료를 받는 중');
    const list = await officialBuildings([lon - dx, lat - dy, lon + dx, lat + dy], signal);
    return list.length ? JSON.stringify(list) : null;
  } catch (e) {
    if (!signal.aborted) vstate(`V-World에서 받지 못해 기본 건물 자료를 씁니다. (${e.message})`);
    return null;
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
  flight.skip();
  const c = h('canvas'), g = copyView(c), k = c.width / $('gl').clientWidth;
  g.font = `${12 * k}px sans-serif`;
  const dark = inSky() || state.photo;
  g.fillStyle = dark ? '#fff' : '#16284a';
  if (dark) { g.shadowColor = '#000'; g.shadowBlur = 4 * k; }
  g.fillText(`anySky3d ${inSky() ? sky.caption() : `${state.date} ${state.heat ? '8~16시 일조' : hhmm(state.minute)}`}  © OpenStreetMap contributors, OpenMapTiles, OpenFreeMap${state.photo ? $('credit-photo').textContent : ''}`, 12 * k, c.height - 12 * k);
  download(await toBlob(c), fileName('png'));
}
async function share() {
  saveHash();
  try { await navigator.clipboard.writeText(location.href); toast('링크를 복사했습니다. 지금 위치, 날짜, 시점이 그대로 열립니다.'); }
  catch { toast('복사하지 못했습니다. 주소창의 주소를 복사해 주세요.'); }
}

// ---- 연결 ----
function bind() {
  hands = {
    // 오른쪽 단추나 두 손가락: 지도에서는 돌리고 기울이기, 하늘 보기에서는 앞뒤로 걷기
    orbit: (a, b) => { if (inSky()) { if (state.ready && b && engine.walk(b * 1.6, 0)) went(); } else { engine.orbit(a, b); redraw(); } saveSoon(); },
    pan: (a, b) => { if (inSky()) { engine.drag_look(a, b); sky.looked(); } else { engine.pan(a, b); state.went = 'map'; if (state.ready) moved(); } redraw(); saveSoon(); },
    zoom: (f) => { if (inSky()) { const l = engine.look(); engine.set_look(l[0], l[1], l[2] * f); } else { engine.zoom(f); if (state.ready) moved(); } redraw(); saveSoon(); },
    arrow: (x, y) => {
      if (!inSky()) { hands.pan(-x * 0.05, y * 0.05); return; }
      if (x) { const l = engine.look(); engine.set_look(l[0] + x * 5, l[1], l[2]); sky.looked(); redraw(); saveSoon(); } else walk(y);
    },
    release: () => walk(0),
    tap: async (u, v) => {
      $('results').hidden = true;
      closeMenus();
      if (!state.ready) return;
      const hit = engine.ground_hit(u, v);
      if (inSky()) { if (!hit.length) sky.tap(u, v); else if (hit[4] < 800) glide(...hit); return; }
      let picked = engine.select_at(u, v);
      // 정밀한 장면 밖을 눌렀으면 그곳부터 정밀하게 세운다
      if (!picked && hit.length && Math.max(Math.abs(hit[2]), Math.abs(hit[3])) > state.half) {
        more('이곳의 건물 정보를 읽는 중');
        const ok = await follow(hit[0], hit[1], { now: true });
        more('');
        if (ok && !inSky()) picked = engine.select_at(u, v);
      }
      whoIs(picked); // 카드가 '찾는 중'을 알 수 있게 먼저 부른다
      showCard(picked);
      if (picked) { keepVisible(state.pin); saveSoon(); }
      redraw();
    },
  };
  // 고개를 돌리는 동안 다른 것을 누르면 먼저 도착한 다음 그 일을 한다
  for (const k of ['click', 'input', 'change']) document.addEventListener(k, (e) => { if ('turn' in document.body.dataset && !(swinging && e.target.closest?.('[data-face],#north'))) flight.skip(); }, true);
  // 나는 동안 화면을 누르거나 굴리면 바로 도착한다
  for (const k of ['pointerdown', 'wheel', 'keydown']) $('stage').addEventListener(k, (e) => { if (flight.on && e.key !== 'Tab') { flight.skip(); e.stopPropagation(); if (k !== 'pointerdown') e.preventDefault(); } }, { capture: true, passive: false });
  bindGestures($('gl'), hands);
  for (const b of document.querySelectorAll('[data-walk]')) {
    b.addEventListener('pointerdown', (e) => { b.setPointerCapture(e.pointerId); walk(+b.dataset.walk); });
    for (const k of ['pointerup', 'pointercancel', 'blur', 'keyup']) b.addEventListener(k, () => walk(0));
    b.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') walk(+b.dataset.walk); });
    b.addEventListener('contextmenu', (e) => e.preventDefault());
  }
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
      pickDate(dayFor(b.dataset.day));
    });
  }
  $('mode-shadow').addEventListener('click', () => setHeat(false));
  $('mode-heat').addEventListener('click', () => setHeat(true));
  for (const b of document.querySelectorAll('[data-go]')) b.addEventListener('click', () => { if (b.dataset.go !== state.mode) setMode(b.dataset.go); });
  $('north').addEventListener('click', () => { if (!state.ready) return; if (inSky()) { sky.north(); return; } const c = engine.camera(); engine.set_camera(0, c[1], c[2], c[3], c[4]); redraw(); saveHash(); });
  let tilt = 42;
  $('flat').addEventListener('click', () => {
    const c = engine.camera();
    if (c[1] <= 85) tilt = c[1];
    engine.set_camera(c[0], c[1] > 85 ? tilt : 90, c[2], c[3], c[4]);
    redraw(); saveHash();
  });
  $('photo').addEventListener('click', () => setPhoto(!state.photo));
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
  $('kkey').value = kakaoKey();
  $('kakao').addEventListener('submit', async (e) => {
    e.preventDefault();
    setKakaoKey($('kkey').value.trim());
    forget();
    if (!kakaoKey()) { $('kstate').textContent = ''; return; }
    $('kstate').textContent = '연결하는 중입니다.';
    try { await loadKakao(); $('kstate').textContent = '연결했습니다. 건물을 누르면 카카오맵의 이름과 시설이 나옵니다.'; } catch (err) { $('kstate').textContent = `연결하지 못했습니다. ${err.message}`; }
    refreshCard();
  });
  $('kclear').addEventListener('click', () => { $('kkey').value = ''; setKakaoKey(''); forget(); $('kstate').textContent = '키를 지웠습니다.'; });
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
  dock = createDock({ toast, moved: () => { if (state.ready) resize(); } });
  new ResizeObserver(resize).observe($('stage'));
  $('gl').addEventListener('webglcontextlost', (e) => { e.preventDefault(); state.ready = false; stop(); toast('그래픽 장치 연결이 끊겼습니다. 새로고침해 주세요.'); });
}

/** 아직 걸어 본 적이 없으면 걷는 법을 알린다 */
function hint() {
  if (state.mode === 'star') return; // 별 화면은 별을 누르는 법을 먼저 알린다
  try { if (localStorage.getItem('anysky3d-walked')) return; } catch { return; }
  toast('땅을 누르면 그곳으로 가고, ∧ 단추를 누르고 있으면 바라보는 쪽으로 걸어갑니다.');
}
/** 지도를 가리지 않는 작은 알림 */
function more(text) {
  $('more').hidden = !text;
  if (text) $('more').lastElementChild.textContent = text;
}

async function start() {
  try {
    const module = await WebAssembly.compile(Uint8Array.from(atob(globalThis.BYEOT_WASM), (c) => c.charCodeAt(0)));
    await init({ module_or_path: module });
    engine = new Engine($('gl'), matchMedia('(pointer: coarse)').matches ? 2048 : 4096);
    flight = createFlight({ engine, veil: $('veil'), paint: copyView, draw });
    sky = createSky({ head: turnHead, turn: (change) => turnSky(change).then(() => { saveHash(); moved(); }), engine, state, redraw, save: saveHash, toast });
    let slow;
    stream = createStream({
      engine, module, sources: photoSources, onPhoto: (name) => { $('credit-photo').textContent = ` · 위성사진 ${name}`; },
      onAdd: redraw,
      // 둘레 건물이 해를 가릴 수 있으니 보이는 때를 다시 잰다
      onIdle: () => { if (flight.on) { state.walked = true; return; } if (inSky() && state.ready && !walking.dir) { engine.settle(); sky.refresh(); redraw(); } },
      onBusy: (n) => { clearTimeout(slow); if (n) slow = setTimeout(() => more('둘레 지도를 이어 받는 중'), 700); else more(''); },
    });
  } catch (e) {
    console.error(e);
    toast(`3D 화면을 시작하지 못했습니다. ${e.message ?? e}`);
    return;
  }
  bind();
  try { setPhoto(localStorage.getItem('anysky3d-photo') !== '0'); } catch { setPhoto(true); }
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
