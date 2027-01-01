// 카카오맵 연결(선택). 사용자가 발급받은 JavaScript 키로 카카오의 공식 창구(JavaScript SDK)만 부른다.
const STORE = 'anysky3d-kakao-key';
let memory = '', sdk, sdkKey;

export const kakaoKey = () => { try { return localStorage.getItem(STORE) ?? memory; } catch { return memory; } };
export function setKakaoKey(k) {
  memory = k;
  try { if (k) localStorage.setItem(STORE, k); else localStorage.removeItem(STORE); } catch { /* 저장이 막힌 브라우저에서는 창을 닫을 때까지만 쓴다 */ }
}

/** SDK를 불러온다. 키나 도메인이 틀리면 여기서 실패한다 */
export function loadKakao() {
  if (sdk && sdkKey === kakaoKey()) return sdk;
  sdkKey = kakaoKey();
  return sdk = new Promise((ok, no) => {
    const s = document.createElement('script');
    s.src = `https://dapi.kakao.com/v2/maps/sdk.js?${new URLSearchParams({ appkey: sdkKey, libraries: 'services', autoload: 'false' })}`;
    s.onload = () => (globalThis.kakao?.maps ? kakao.maps.load(() => ok(kakao.maps)) : no(new Error('카카오맵을 열지 못했습니다')));
    s.onerror = () => { sdk = null; s.remove(); no(new Error('키나 등록한 도메인을 확인해 주세요')); };
    document.head.append(s);
  });
}

/** 그 자리의 주소와 건물 이름, 안에 든 가게와 시설 */
export async function kakaoBuilding([lat, lon]) {
  const maps = await loadKakao(), { services } = maps, at = new maps.LatLng(lat, lon);
  const call = (f) => new Promise((ok) => { const t = setTimeout(() => ok([]), 8000); f((r, status) => { clearTimeout(t); ok(status === services.Status.OK ? r : []); }); });
  const [hit] = await call((cb) => new services.Geocoder().coord2Address(lon, lat, cb));
  const road = hit?.road_address, name = road?.building_name ?? '';
  const ps = new services.Places(), by = { location: at, radius: 25, sort: services.SortBy.DISTANCE };
  const codes = ['CS2', 'FD6', 'CE7', 'HP8', 'PM9', 'BK9', 'SC4', 'AC5', 'PO3', 'MT1', 'AD5', 'CT1'];
  const [lists, flats] = await Promise.all([
    Promise.all(codes.map((c) => call((cb) => ps.categorySearch(c, cb, by)))),
    // 아파트 동은 "○○아파트 101동"이라는 장소로 들어 있다
    name ? call((cb) => ps.keywordSearch(name, cb, { ...by, radius: 60 })) : [],
  ]);
  const places = lists.flat().sort((a, b) => a.distance - b.distance).slice(0, 20).map((p) => ({ name: p.place_name, kind: p.category_group_name, main: false }));
  const flat = flats.find((p) => /\d+동$/.test(p.place_name));
  return {
    name, dong: flat?.place_name.match(/(\d+동)$/)[1] ?? '', places, address: road?.address_name ?? hit?.address?.address_name ?? '',
    use: flats.some((p) => /아파트/.test(p.category_name)) ? '아파트' : '',
  };
}
