// 지도 타일 받기. 키가 필요 없는 공개 서버만 쓴다.
const VECTOR_META = 'https://tiles.openfreemap.org/planet';
const DEM = 'https://elevation-tiles-prod.s3.amazonaws.com/terrarium';

let template;
async function vectorUrl() {
  template ??= getJson(VECTOR_META).then((j) => j.tiles[0]);
  try { return await template; } catch (e) { template = undefined; throw e; }
}

async function get(url, signal) {
  const r = await fetch(url, { signal: signal ?? AbortSignal.timeout(20000) });
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return r;
}
export const getJson = async (url, signal) => (await get(url, signal)).json();

const fill = (t, z, [x, y]) => t.replace('{z}', z).replace('{x}', x).replace('{y}', y);

/** 앱에 함께 넣은 예시 구역(여의도). 인터넷이 없어도 열린다. */
async function sampleTile(name) {
  const b64 = globalThis.BYEOT_SAMPLE?.[name];
  if (!b64) return null;
  const raw = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
  if (name.endsWith('.png')) return raw;
  const stream = new Blob([raw]).stream().pipeThrough(new DecompressionStream('gzip'));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

const Z = 14, KEEP = 90;
const kept = new Map();

/** 타일 하나의 바이트. 최근에 받은 것은 다시 받지 않는다. kind: vector, dem, far */
export function tile(kind, [x, y], z = Z) {
  const key = `${kind}/${z}/${x}/${y}`;
  let p = kept.get(key);
  kept.delete(key);
  if (!p) {
    p = (async () => {
      const own = await sampleTile({ vector: `${x}-${y}.pbf`, dem: `${x}-${y}.png`, far: `far-${x}-${y}.png` }[kind]);
      if (own) return own;
      const url = kind === 'vector' ? fill(await vectorUrl(), z, [x, y]) : `${DEM}/${z}/${x}/${y}.png`;
      return new Uint8Array(await (await get(url)).arrayBuffer());
    })();
    p.catch(() => { if (kept.get(key) === p) kept.delete(key); });
  }
  kept.set(key, p);
  if (kept.size > KEEP) kept.delete(kept.keys().next().value);
  return p;
}

/** 먼 산과 바다의 고도 타일. 받지 못한 것이 있으면 그 수를 돌려준다. */
export async function loadFar(engine, signal) {
  const { z, tiles } = JSON.parse(engine.far_tiles());
  const all = await Promise.allSettled(tiles.map((t) => tile('far', t, z)));
  if (signal.aborted) return 0;
  let lost = 0;
  all.forEach((r, i) => { if (r.status === 'fulfilled') engine.add_far(...tiles[i], r.value); else lost++; });
  return lost;
}

/** 장면에 필요한 타일을 모두 받는다. 돌려주는 값을 fillTiles로 엔진에 넣는다. */
export async function loadTiles(need, onProgress, signal, { tolerant = false } = {}) {
  const total = need.vector.tiles.length + need.dem.tiles.length;
  let done = 0;
  const load = (kind, list) => list.map((t) => tile(kind, t).then((data) => { onProgress(++done, total); return [...t, data]; }));
  const [v, d] = await Promise.all([Promise.allSettled(load('vector', need.vector.tiles)), Promise.allSettled(load('dem', need.dem.tiles))]);
  signal.throwIfAborted();
  const bad = v.find((r) => r.status === 'rejected'), got = (l) => l.filter((r) => r.status === 'fulfilled').map((r) => r.value);
  // 하늘 보기에서는 지도를 못 받아도 하늘은 보여 준다
  if (bad && !tolerant) throw bad.reason;
  const flat = d.some((r) => r.status === 'rejected');
  return {
    vector: got(v), dem: got(d), flat,
    warn: bad ? '지도 자료를 받지 못했습니다. 인터넷에 연결하면 이곳의 땅과 건물이 나옵니다.' : flat ? '지형 자료를 받지 못해 평지로 표시합니다.' : '',
  };
}
export function fillTiles(engine, { vector, dem }) {
  for (const t of vector) engine.add_vector(...t);
  for (const t of dem) engine.add_dem(...t);
}

/** 장소 검색 (Nominatim). 이용 규칙에 따라 엔터를 눌렀을 때만 한 번 부른다. */
export async function searchPlace(q) {
  const m = q.match(/^\s*(-?\d+(?:\.\d+)?)\s*[, ]\s*(-?\d+(?:\.\d+)?)\s*$/);
  if (m) return [{ name: `${m[1]}, ${m[2]}`, detail: '좌표', lat: +m[1], lon: +m[2] }];
  // Nominatim은 어느 주소에서 온 요청인지(Referer) 없으면 거절한다. 파일로 열면 그 주소가 없다.
  if (!location.protocol.startsWith('http')) throw new Error('FILE');
  const p = new URLSearchParams({ format: 'jsonv2', countrycodes: 'kr', 'accept-language': 'ko', limit: '6', q });
  const list = await getJson(`https://nominatim.openstreetmap.org/search?${p}`);
  // 버스 정류장이나 가게보다 역과 동네를 먼저 보여 준다
  const first = (r) => ['railway', 'place', 'boundary'].includes(r.category) ? 0 : 1;
  return list.sort((a, b) => first(a) - first(b)).map((r) => ({
    name: r.name || r.display_name.split(',')[0], detail: r.display_name, lat: +r.lat, lon: +r.lon,
  }));
}
