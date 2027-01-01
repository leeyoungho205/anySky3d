// OpenStreetMap의 건물 태그(이름, 동, 용도, 층수). 공용 서버에 부담을 주지 않도록
// 동네 한 구역을 한 번에 받아 두고, 그 안의 건물은 다시 묻지 않는다.
import { getJson } from './tiles.js';

const HOSTS = ['overpass.private.coffee', 'overpass-api.de'];
const STEP = 0.005, EDGE = 0.0008, WEEK = 7 * 864e5; // 구역 한 변은 약 500 m
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const cells = new Map();

async function ask(q) {
  let why;
  // 바쁘면 "10초 뒤에 다시"라고 답하는 서버라 그만큼 쉬었다가 한 번만 더 묻는다
  for (let i = 0; i < 2; i++) {
    if (i) await wait(11000);
    for (const host of HOSTS) {
      try { return await getJson(`https://${host}/api/interpreter?data=${encodeURIComponent(q)}`, AbortSignal.timeout(12000)); } catch (e) { why = e; }
    }
  }
  throw why;
}
/** 브라우저에 일주일 동안 둔다. 저장이 막힌 곳에서는 그냥 받는다 */
async function stored(key, make) {
  const url = `https://anysky3d.invalid/osm/${key}`, box = await globalThis.caches?.open('anysky3d-osm').catch(() => null);
  const old = await box?.match(url).catch(() => null);
  if (old && Date.now() - +old.headers.get('x-at') < WEEK) return old.json();
  const data = await make();
  await box?.put(url, new Response(JSON.stringify(data), { headers: { 'x-at': String(Date.now()) } })).catch(() => {});
  return data;
}

/** 그 자리가 든 구역의 { own: 건물들, sites: 아파트 단지·학교·병원의 터 } */
export function osmAround([lat, lon]) {
  const r = Math.floor(lat / STEP), c = Math.floor(lon / STEP), key = `${r}_${c}`;
  let p = cells.get(key);
  if (!p) {
    const b = [r * STEP - EDGE, c * STEP - EDGE, (r + 1) * STEP + EDGE, (c + 1) * STEP + EDGE].map((v) => v.toFixed(5)).join(',');
    const site = '["landuse"="residential"]["name"]', yard = '["amenity"~"^(school|kindergarten|university|college|hospital)$"]["name"]["building"!~"."]';
    p = stored(key, async () => {
      const { elements = [] } = await ask(`[out:json][timeout:15];(way["building"](${b});rel["building"](${b}););out tags center;(way${site}(${b});rel${site}(${b});way${yard}(${b});rel${yard}(${b}););out tags geom;`);
      const line = (g) => (g ?? []).filter(Boolean).map((v) => [v.lat, v.lon]);
      return {
        own: elements.filter((x) => x.center && x.tags).map((x) => ({ at: [x.center.lat, x.center.lon], tags: x.tags })),
        sites: elements.filter((x) => !x.center && x.tags).map((x) => ({ tags: x.tags, rings: (x.members ? x.members.filter((m) => m.role !== 'inner').map((m) => line(m.geometry)) : [line(x.geometry)]).filter((g) => g.length > 2) })),
      };
    });
    p.catch(() => cells.delete(key));
    cells.set(key, p);
  }
  return p;
}

/** 여러 조각으로 나뉜 둘레라도 선분을 모두 모아 세면 안팎을 알 수 있다 */
export function inRings([lat, lon], rings) {
  let odd = false;
  for (const g of rings) for (let i = 1; i < g.length; i++) {
    const [a, b] = [g[i - 1], g[i]];
    if ((a[0] > lat) !== (b[0] > lat) && lon < ((b[1] - a[1]) * (lat - a[0])) / (b[0] - a[0]) + a[1]) odd = !odd;
  }
  return odd;
}
