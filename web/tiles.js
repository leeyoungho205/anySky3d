// 지도 타일 받기. 키가 필요 없는 공개 서버만 쓴다.
const VECTOR_META = 'https://tiles.openfreemap.org/planet';
const DEM = 'https://elevation-tiles-prod.s3.amazonaws.com/terrarium';

let template;
async function vectorUrl() {
  template ??= getJson(VECTOR_META).then((j) => j.tiles[0]);
  try { return await template; } catch (e) { template = undefined; throw e; }
}

async function get(url, signal) {
  const timeout = AbortSignal.timeout(20000);
  const r = await fetch(url, { signal: signal ? AbortSignal.any([signal, timeout]) : timeout });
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

/** 먼 산과 바다의 고도 타일. 받지 못한 것이 있으면 그 수를 돌려준다. */
export async function loadFar(engine, signal) {
  const { z, tiles } = JSON.parse(engine.far_tiles());
  let lost = 0;
  await Promise.all(tiles.map(async ([x, y]) => {
    try {
      const raw = await sampleTile(`far-${x}-${y}.png`) ?? new Uint8Array(await (await get(`${DEM}/${z}/${x}/${y}.png`, signal)).arrayBuffer());
      if (!signal.aborted) engine.add_far(x, y, raw);
    } catch { lost++; }
  }));
  return lost;
}

/** 필요한 타일을 모두 받아 엔진에 넣는다. 지형이 빠지면 평지로 그리고 경고를 돌려준다. */
export async function loadTiles(engine, need, onProgress, signal, { tolerant = false } = {}) {
  const total = need.vector.tiles.length + need.dem.tiles.length;
  let done = 0;
  const load = async (kind, tile, url) => {
    const ext = kind === 'dem' ? 'png' : 'pbf';
    const data = (await sampleTile(`${tile[0]}-${tile[1]}.${ext}`))
      ?? new Uint8Array(await (await get(await url(), signal)).arrayBuffer());
    onProgress(++done, total);
    return [tile, data];
  };
  const all = need.vector.tiles.map((t) => load('vector', t, async () => fill(await vectorUrl(), need.vector.z, t)));
  // 하늘 보기에서는 지도를 못 받아도 하늘은 보여 준다
  let noMap = false;
  const vector = tolerant ? Promise.allSettled(all).then((r) => { noMap = r.some((x) => x.status === 'rejected'); return r.filter((x) => x.value).map((x) => x.value); }) : Promise.all(all);
  const dem = Promise.allSettled(need.dem.tiles.map((t) =>
    load('dem', t, () => `${DEM}/${need.dem.z}/${t[0]}/${t[1]}.png`)));
  const [v, d] = await Promise.all([vector, dem]);
  signal?.throwIfAborted();
  for (const [t, bytes] of v) engine.add_vector(t[0], t[1], bytes);
  let missing = 0;
  for (const r of d) {
    if (r.status === 'fulfilled') engine.add_dem(r.value[0][0], r.value[0][1], r.value[1]);
    else missing++;
  }
  if (noMap) return '지도 자료를 받지 못했습니다. 인터넷에 연결하면 이곳의 땅과 건물이 나옵니다.';
  return missing ? '지형 자료를 받지 못해 평지로 표시합니다.' : '';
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
