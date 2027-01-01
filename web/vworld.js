// 국토교통부 V-World 연결. 사용자가 발급받은 인증키로 브라우저가 직접 부른다.
// 키는 이 기기의 브라우저에만 저장하고 다른 곳으로 보내지 않는다.
const STORE = 'anysky3d-vworld-key', API = 'https://api.vworld.kr/req/';
let memory = '';

export const vworldKey = () => { try { return localStorage.getItem(STORE) ?? memory; } catch { return memory; } };
export function setVworldKey(k) {
  memory = k;
  try { if (k) localStorage.setItem(STORE, k); else localStorage.removeItem(STORE); } catch { /* 저장이 막힌 브라우저에서는 창을 닫을 때까지만 쓴다 */ }
}

let seq = 0;
/** V-World는 fetch를 허용하지 않을 수 있어, 문서에 있는 callback(JSONP) 방식으로 부른다 */
function call(path, params, signal) {
  return new Promise((ok, no) => {
    const cb = `byeotCb${++seq}`, s = document.createElement('script');
    const end = (f, v) => { clearTimeout(timer); delete globalThis[cb]; s.remove(); f(v); };
    const timer = setTimeout(() => { globalThis[cb] = () => {}; end(no, new Error('응답이 없습니다')); }, 15000);
    globalThis[cb] = (r) => {
      const x = r?.response;
      if (x?.status === 'OK') end(ok, x);
      else if (x?.status === 'NOT_FOUND') end(ok, null);
      else end(no, new Error(x?.error?.text ?? x?.status ?? '알 수 없는 응답'));
    };
    s.onerror = () => end(no, new Error('연결하지 못했습니다'));
    signal?.addEventListener('abort', () => end(no, new Error('취소')));
    s.src = `${API}${path}?${new URLSearchParams({ version: '2.0', format: 'json', errorFormat: 'json', crs: 'EPSG:4326', key: vworldKey(), domain: location.hostname, ...params, callback: cb })}`;
    document.head.append(s);
  });
}

/** 건축물대장의 높이·층수가 붙은 건물 윤곽(GIS건물통합정보). box = [서, 남, 동, 북] */
export async function officialBuildings(box, signal) {
  const page = (n) => call('data', { service: 'data', request: 'GetFeature', data: 'LT_C_BLDGINFO', size: 1000, page: n, geomFilter: `BOX(${box.map((v) => v.toFixed(6)).join(',')})` }, signal);
  const first = await page(1);
  if (!first) return [];
  const list = [...(first.result?.featureCollection?.features ?? [])], total = Math.min(20, Number(first.page?.total ?? 1));
  for (let n = 2; n <= total; n += 4) {
    const more = await Promise.all([0, 1, 2, 3].filter((k) => n + k <= total).map((k) => page(n + k)));
    for (const m of more) list.push(...(m?.result?.featureCollection?.features ?? []));
  }
  return list;
}

/** 장소 이름과 도로명·지번 주소 찾기 */
export async function searchOfficial(q) {
  const ask = (p) => call('search', { service: 'search', request: 'search', size: 5, query: q, ...p }).catch((e) => e);
  const all = await Promise.all([ask({ type: 'place' }), ask({ type: 'address', category: 'road' }), ask({ type: 'address', category: 'parcel' })]);
  if (all.every((r) => r instanceof Error)) throw all[0];
  return all.flatMap((r) => (r instanceof Error ? [] : r?.result?.items ?? [])).map((x) => ({
    name: x.title || x.address?.bldnm || x.address?.road || x.address?.parcel || q,
    detail: [x.address?.road, x.address?.parcel].filter(Boolean).join(' · '), lat: +x.point.y, lon: +x.point.x,
  })).filter((r) => Number.isFinite(r.lat) && Number.isFinite(r.lon)).slice(0, 8);
}
