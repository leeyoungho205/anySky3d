// 고른 건물이 무엇인지: 건축물대장(V-World) → 카카오맵 → OpenStreetMap → 지도 타일 순으로 믿고 합친다.
import { kakaoBuilding, kakaoKey } from './kakao.js';
import { inRings, osmAround } from './osm.js';

/** 건축물 용도 코드(다섯 자리)의 앞 두 자리 */
const LEDGER = {
  '01': '단독주택', '02': '공동주택', '03': '제1종 근린생활시설', '04': '제2종 근린생활시설', '05': '문화·집회시설', '06': '종교시설', '07': '판매시설', '08': '운수시설', '09': '의료시설', 10: '교육연구시설',
  11: '노유자시설', 12: '수련시설', 13: '운동시설', 14: '업무시설', 15: '숙박시설', 16: '위락시설', 17: '공장', 18: '창고시설', 19: '위험물 저장·처리시설', 20: '자동차 관련 시설', 21: '동식물 관련 시설',
  22: '자원순환 관련 시설', 23: '교정·군사시설', 24: '방송통신시설', 25: '발전시설', 26: '묘지 관련 시설', 27: '관광휴게시설', 28: '장례시설',
};
const HOME = { '02001': '아파트', '02002': '연립주택', '02003': '다세대주택', '02004': '기숙사', '01001': '단독주택', '01002': '다중주택', '01003': '다가구주택' };
export const ledgerUse = (v) => (!v ? '' : /^\d{5}$/.test(v) ? HOME[v] ?? LEDGER[v.slice(0, 2)] ?? '' : v);

/** OpenStreetMap의 building, amenity 등의 값 */
const USE = {
  apartments: '아파트', residential: '주거용', house: '단독주택', detached: '단독주택', dormitory: '기숙사', commercial: '상업용', retail: '상가', supermarket: '마트', office: '업무용', officetel: '오피스텔', industrial: '공장', warehouse: '창고',
  school: '학교', kindergarten: '유치원', university: '대학교', college: '대학', library: '도서관', hospital: '병원', clinic: '의원', hotel: '호텔', motel: '숙박시설', guest_house: '숙박시설', church: '교회', cathedral: '성당', temple: '절', place_of_worship: '종교시설', religious: '종교시설',
  public: '공공시설', civic: '공공시설', government: '관공서', townhall: '관공서', police: '경찰서', fire_station: '소방서', post_office: '우체국', courthouse: '법원', train_station: '역', transportation: '교통시설', parking: '주차장', stadium: '경기장', sports_centre: '체육시설', sports_hall: '체육관', theatre: '공연장', museum: '박물관', greenhouse: '온실', garage: '차고', garages: '차고', bank: '은행', embassy: '대사관', research_institute: '연구소',
};
/** 지도 타일의 분류. [시설 하나의 이름, 이것만으로 건물 용도를 말해도 되는가] */
const PLACE = {
  school: ['학교', 1], college: ['대학', 1], hospital: ['병원', 1], town_hall: ['관공서', 1], police: ['경찰', 1], fire_station: ['소방서', 1], library: ['도서관', 1], museum: ['박물관', 1], place_of_worship: ['종교시설', 1], lodging: ['숙박', 1], railway: ['역', 1], stadium: ['경기장', 1], theatre: ['공연장', 1], cinema: ['영화관', 1],
  shop: ['가게'], clothing_store: ['옷 가게'], grocery: ['식료품'], restaurant: ['음식점'], fast_food: ['음식점'], cafe: ['카페'], bar: ['술집'], beer: ['술집'], bakery: ['빵집'], bank: ['은행'], pharmacy: ['약국'], doctors: ['의원'], dentist: ['치과'], office: ['사무실'], post: ['우체국'], parking: ['주차장'], attraction: ['볼거리'], art_gallery: ['미술관'], sports_centre: ['체육시설'], music: ['음악'], laundry: ['세탁소'], ice_cream: ['아이스크림'], veterinary: ['동물병원'], hairdresser: ['미용실'], car: ['자동차'], fuel: ['주유소'],
};
const placeKind = (s) => (PLACE[s.sub] ?? PLACE[s.class])?.[0] ?? '';

/** "래미안 101동", "101" → 101동 */
export function dongOf(text, bare = false) {
  const t = String(text ?? '').trim();
  const m = t.match(/(?:^|\s|\()(?:제)?(\d{1,4}(?:-\d+)?|[A-Z]|[가-하])\s*동(?=$|\s|[()])/);
  return m ? `${m[1]}동` : bare && /^\d{1,4}$/.test(t) ? `${t}동` : '';
}
const withoutDong = (name, dong) => (dong ? name.replace(new RegExp(`\\s*\\(?(?:제)?${dong.replace('동', '\\s*동')}\\)?\\s*$`), '').trim() : name);

/** 지도 타일에 든 것만으로 알 수 있는 것. 인터넷 없이도 된다 */
export function fromTiles(spots) {
  const places = [], names = new Map();
  for (const s of spots) {
    if (s.class !== 'number') {
      if (!places.some((p) => p.name === s.name)) places.push({ name: s.name, kind: placeKind(s), main: !!(PLACE[s.sub] ?? PLACE[s.class])?.[1] });
      continue;
    }
    // "359, 혜원빌딩 2층 201호" → 혜원빌딩
    const words = s.name.split(',').slice(1).join(' ').replace(/\([^)]*\)/g, ' ').split(/\s+/).filter(Boolean);
    const room = words.findIndex((w) => /^(지하|지상)?(제|지|[BbF])?\d[\d~,.\-]*(층|호|F|호실)?$|^[A-Z]\d+호$|^(지하|지상|일부|전체)$/.test(w)), n = words.slice(0, room < 0 ? undefined : room).join(' ');
    if (n.length > 1 && !/^\d+$/.test(n)) names.set(n, (names.get(n) ?? 0) + 1);
  }
  const top = [...names].sort((a, b) => b[1] - a[1])[0]?.[0] ?? '', dong = dongOf(top), main = places.find((p) => p.main);
  const shops = places.filter((p) => !p.main).length;
  return { name: withoutDong(top, dong) || '', dong, use: main?.kind ?? (shops > 2 ? '상가' : ''), places, address: '' };
}

const near = (a, b) => Math.hypot((a[0] - b[0]) * 111000, (a[1] - b[1]) * 88000);
const tagUse = (t) => USE[t.amenity] ?? USE[t.office === 'government' ? 'government' : ''] ?? (t.tourism && USE[t.tourism]) ?? (t.leisure && USE[t.leisure]) ?? USE[t.building] ?? USE[t['building:use']] ?? (t.office ? '업무용' : t.shop ? '상가' : '');
/** 건물 윤곽의 태그와, 그 건물이 든 단지의 이름 */
async function fromOsm(inside, box) {
  const { own: all, sites } = await osmAround(inside);
  const mid = [(box[0] + box[2]) / 2, (box[1] + box[3]) / 2];
  const own = all.map((x) => ({ t: x.tags, d: near(x.at, mid) })).sort((x, y) => x.d - y.d)[0];
  const t = own && own.d < 12 ? own.t : {}, site = sites.find((x) => inRings(inside, x.rings))?.tags;
  const flat = ['apartments', 'residential'].includes(t.building), raw = t['name:ko'] ?? t.name ?? '', house = t['addr:housename'] ?? '';
  const dong = dongOf(raw, flat) || dongOf(house, flat) || dongOf(t.ref, flat) || dongOf(t['addr:unit'], flat);
  const left = (v) => { const n = withoutDong(v, dong); return /^\d*$/.test(n) ? '' : n; };
  const road = t['addr:street'] && t['addr:housenumber'] ? `${t['addr:street']} ${t['addr:housenumber']}` : '';
  return { name: left(raw) || left(house) || (site?.['name:ko'] ?? site?.name ?? ''), dong, use: tagUse(t) || USE[site?.amenity] || (site?.landuse === 'residential' ? '아파트 단지' : ''), address: road, places: [], levels: +t['building:levels'] || 0, flats: +t['building:flats'] || 0, built: t.start_date?.match(/^\d{4}/)?.[0] ?? '' };
}
const kept = new Map();
export const aboutKey = (b) => b.inside.map((v) => v.toFixed(6)).join();
/** 지금까지 아는 것을 합친다. 앞의 자료에 없는 칸만 뒤의 자료로 채운다 */
export function about(b) {
  const l = b.info, dong0 = l ? dongOf(l.dong, true) || l.dong : '';
  const k = kept.get(aboutKey(b)), all = [l && { name: withoutDong(l.name, dongOf(l.name)), dong: dong0 || dongOf(l.name), use: ledgerUse(l.usage), from: '건축물대장' }, ...(k?.found ?? []), { ...fromTiles(b.spots), from: 'OpenStreetMap' }].filter(Boolean);
  const pick = (f) => all.find((a) => a[f])?.[f] ?? '', places = [];
  for (const a of all) for (const p of a.places ?? []) if (!places.some((q) => q.name === p.name)) places.push(p);
  // 동이 다른 자료에서 왔더라도 이름과 나란히 보여 준다
  const name = pick('name') || (places.find((p) => p.main)?.name ?? '');
  return { name, dong: pick('dong'), use: pick('use'), address: pick('address'), levels: pick('levels'), flats: pick('flats'), built: pick('built'), places: places.filter((p) => p.name !== name), from: [...new Set(all.filter((a) => a.name || a.dong || a.use || a.places?.length || a.address).map((a) => a.from))], wait: !!k?.wait, failed: !!k?.failed };
}
/** 인터넷에서 더 찾는다. 하나씩 올 때마다 tell을 부른다. 건물을 누를 때만 부르고, 카드를 다시 그릴 때는 부르지 않는다 */
export async function askAbout(b, tell) {
  const key = aboutKey(b), old = kept.get(key);
  if (old && (old.wait || !old.failed)) return;
  const k = { found: [], wait: true, failed: false };
  kept.set(key, k);
  if (kept.size > 200) kept.delete(kept.keys().next().value);
  const slots = [null, null];
  const put = (i, from) => (r) => { if (!r) return; slots[i] = { ...r, from }; k.found = slots.filter(Boolean); tell(); };
  const all = await Promise.allSettled([
    kakaoKey() ? kakaoBuilding(b.inside).then(put(0, '카카오맵')) : null,
    fromOsm(b.inside, b.box).then(put(1, 'OpenStreetMap')),
  ]);
  k.wait = false;
  k.failed = all[1].status === 'rejected';
  tell();
}
export const forget = () => kept.clear();

/** 그 자리를 네이버·카카오 지도에서 여는 주소 */
export function mapLinks([lat, lon], name) {
  const at = `${lat.toFixed(6)},${lon.toFixed(6)}`;
  return { naver: `https://map.naver.com/p/search/${encodeURIComponent(at)}`, kakao: `https://map.kakao.com/link/map/${encodeURIComponent((name || '고른 건물').replaceAll(',', ' '))},${at}` };
}
