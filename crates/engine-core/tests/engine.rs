use engine_core::geo::*;
use engine_core::scene::{make_building, Scene, SceneBuilder};
use engine_core::sun::{position, rise_set, Date};
use engine_core::terrain::Terrain;
use engine_core::{glb, mvt, shade};

const SEOUL: (f64, f64) = (37.5665, 126.9780);
const WINTER: Date = Date { year: 2026, month: 12, day: 22 };
const SUMMER: Date = Date { year: 2026, month: 6, day: 21 };

fn rect(x0: f64, z0: f64, x1: f64, z1: f64) -> Vec<Vec<[f64; 2]>> {
    vec![vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]]]
}

/// 평지 위에 (사각형, 높이) 건물들을 놓은 장면
fn flat(list: &[([f64; 4], f64)]) -> Scene {
    let t = Terrain::flat(600.0);
    let b = list
        .iter()
        .map(|(r, h)| make_building(rect(r[0], r[1], r[2], r[3]), *h, 0.0, &t, 300.0, 600.0).unwrap())
        .collect();
    Scene::from_buildings(Frame::new(SEOUL.0, SEOUL.1), 300.0, t, b)
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} ≠ {b} (허용 {tol})");
}

#[test]
fn 해_뜨고_지는_시각은_천문연구원_발표와_1분_안에서_맞는다() {
    // 서울 기준: 동지 07:43 / 17:17, 하지 05:11 / 19:57
    for (date, up, down) in [(WINTER, 463.0, 1037.0), (SUMMER, 311.0, 1197.0)] {
        let (r, s) = rise_set(SEOUL.0, SEOUL.1, date).unwrap();
        close(r, up, 1.5, "일출");
        close(s, down, 1.5, "일몰");
    }
}

#[test]
fn 남중_고도와_방위() {
    // 남중 때 고도 = 90 − 위도 + 적위
    for (date, decl) in [(WINTER, -23.43), (SUMMER, 23.43)] {
        let best = (660..840)
            .map(|m| position(SEOUL.0, SEOUL.1, date, m as f64))
            .max_by(|a, b| a.elevation.total_cmp(&b.elevation))
            .unwrap();
        close(best.elevation, 90.0 - SEOUL.0 + decl, 0.05, "남중 고도");
        close(best.azimuth, 180.0, 0.6, "남중 방위");
    }
    let am = position(SEOUL.0, SEOUL.1, WINTER, 540.0);
    assert!(am.azimuth > 90.0 && am.azimuth < 180.0 && am.dir()[0] > 0.0, "오전에는 해가 동쪽");
}

#[test]
fn 타일_좌표는_왕복해도_같다() {
    let t = lonlat_to_tile(SEOUL.1, SEOUL.0, 14);
    let l = tile_to_lonlat(t[0], t[1], 14);
    close(l[0], SEOUL.1, 1e-9, "경도");
    close(l[1], SEOUL.0, 1e-9, "위도");
    let f = Frame::new(SEOUL.0, SEOUL.1);
    // 위도 0.01° ≈ 1110 m (북위 37.6°)
    close(-f.to_local(SEOUL.1, SEOUL.0 + 0.01)[1], 1109.9, 0.5, "남북 거리");
}

#[test]
fn 그림자_길이는_삼각비와_맞는다() {
    // 높이 50 m 건물의 남중 때 그림자는 정북으로 50/tan(고도)
    let s = flat(&[([-20.0, -10.0, 20.0, 0.0], 50.0)]);
    let noon = (660..840)
        .map(|m| position(SEOUL.0, SEOUL.1, WINTER, m as f64))
        .max_by(|a, b| a.elevation.total_cmp(&b.elevation))
        .unwrap();
    let len = 50.0 / noon.elevation.to_radians().tan();
    let d = noon.dir();
    assert!(s.occluded([0.0, 0.0, -10.0 - len + 1.0], d), "그림자 끝 1 m 안쪽은 그늘");
    assert!(!s.occluded([0.0, 0.0, -10.0 - len - 1.0], d), "그림자 끝 1 m 바깥은 볕");
    assert!(!s.occluded([0.0, 0.0, 5.0], d), "남쪽은 볕");
}

#[test]
fn 남쪽_벽은_볕들고_북쪽_벽은_동지에_종일_그늘() {
    let s = flat(&[([-20.0, -10.0, 20.0, 10.0], 30.0)]);
    let sun = shade::sun_samples(&s, WINTER);
    let south = s.exposure([0.0, 5.0, 10.0], [0.0, 0.0, 1.0], &sun);
    assert_eq!(south.total_8_16, 480);
    assert_eq!(south.longest_9_15, 360);
    assert!(south.meets);
    let north = s.exposure([0.0, 5.0, -10.0], [0.0, 0.0, -1.0], &sun);
    assert_eq!((north.total_day, north.meets), (0, false));
    let (p, n) = s.south_wall(0);
    assert_eq!((p, n[2]), ([0.0, 10.0], 1.0));
}

#[test]
fn 앞_건물을_낮추면_뒤_건물_아래층에_해가_든다() {
    let mut s = flat(&[([-60.0, 30.0, 60.0, 45.0], 60.0), ([-20.0, -10.0, 20.0, 0.0], 60.0)]);
    let sun = shade::sun_samples(&s, WINTER);
    let floors = |s: &Scene| s.floors(1, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], &sun);
    let before = floors(&s);
    assert_eq!(before.len(), 18);
    assert!(!before[0].meets && before[17].meets, "1층은 그늘, 꼭대기는 볕");
    assert!(before.windows(2).all(|w| w[0].total_8_16 <= w[1].total_8_16), "위층일수록 해가 더 든다");
    s.set_height(0, 9.0);
    assert!(floors(&s)[0].total_8_16 > before[0].total_8_16 + 120);
}

#[test]
fn 격자_분석은_광선_분석과_비슷하다() {
    // 비스듬한 배치까지 섞어 두 방법을 서로 검증한다
    let mut list = vec![];
    for i in 0..6 {
        for j in 0..6 {
            let (x, z) = (-200.0 + i as f64 * 70.0 + j as f64 * 9.0, -200.0 + j as f64 * 70.0);
            list.push(([x, z, x + 28.0, z + 16.0], 12.0 + ((i * 7 + j * 11) % 9) as f64 * 10.0));
        }
    }
    let s = flat(&list);
    let h = s.heatmap(WINTER, 480, 960);
    let sun = shade::sun_samples(&s, WINTER);
    let c = 2.0 * s.half / h.n as f64;
    let (mut diff, mut far, mut count) = (0.0, 0, 0);
    for j in (0..h.n).step_by(17) {
        for i in (0..h.n).step_by(13) {
            let (x, z) = (-s.half + (i as f64 + 0.5) * c, -s.half + (j as f64 + 0.5) * c);
            if s.buildings.iter().any(|b| point_in_rings([x, z], &b.rings)) {
                continue;
            }
            let e = s.exposure([x, 0.0, z], [0.0, 1.0, 0.0], &sun).total_8_16;
            let d = (e - h.minutes[j * h.n + i] as i32).abs();
            diff += d as f64;
            far += (d > 40) as u32;
            count += 1;
        }
    }
    let mean = diff / count as f64;
    println!("비교 {count}점, 평균 차이 {mean:.1}분, 40분 넘게 다른 점 {far}");
    assert!(mean < 6.0 && (far as f64) < count as f64 * 0.02);
}

#[test]
fn 화면에서_누른_면을_찾는다() {
    let s = flat(&[([-10.0, -10.0, 10.0, 10.0], 20.0)]);
    let down = s.pick([0.0, 100.0, 0.0], [0.0, -1.0, 0.0]).unwrap();
    assert_eq!(down.building, Some(0));
    close(down.pos[1], 20.0, 1e-6, "지붕");
    let side = s.pick([0.0, 10.0, 100.0], [0.0, 0.0, -1.0]).unwrap();
    close(side.pos[2], 10.0, 1e-6, "남쪽 벽");
    assert_eq!(side.normal, [0.0, 0.0, 1.0]);
    let k = 0.5f64.sqrt();
    let ground = s.pick([100.0, 50.0, 0.0], [0.0, -k, -k]).unwrap();
    assert!(ground.building.is_none());
    close(ground.pos[2], -50.0, 0.01, "땅");
}

#[test]
fn 메시는_모두_바깥을_본다() {
    // ㄷ자 + 가운데 구멍 건물. 삼각형 방향으로 구한 부피가 실제 부피와 같아야 한다.
    let t = Terrain::flat(600.0);
    let rings = vec![
        vec![[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [0.0, 40.0]],
        vec![[10.0, 10.0], [10.0, 30.0], [30.0, 30.0], [30.0, 10.0]],
    ];
    let b = make_building(rings, 10.0, 0.0, &t, 300.0, 600.0).unwrap();
    close(b.area, 1200.0, 1e-6, "넓이");
    let s = Scene::from_buildings(Frame::new(SEOUL.0, SEOUL.1), 300.0, t, vec![b]);
    let m = s.building_mesh();
    let v = |i: u32| m.vertices[i as usize].pos.map(|c| c as f64);
    let mut vol = 0.0;
    for t in m.indices.chunks(3) {
        let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
        let n = [
            (b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]),
            (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]),
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]),
        ];
        let vn = m.vertices[t[0] as usize].nrm;
        assert!((0..3).map(|i| n[i] * vn[i] as f64).sum::<f64>() > 0.0, "법선과 감는 방향이 어긋남");
        vol += (a[0] * n[0] + (a[1] + 1.0) * n[1] + a[2] * n[2]) / 6.0; // 바닥(y=−1)이 뚫려 있어 그 높이를 0으로
    }
    close(vol, 1200.0 * 11.0, 0.5, "부피");
}

// ---- 벡터 타일을 직접 만들어 해독기를 확인 ----
fn varint(mut v: u64, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}
fn field(tag: u64, body: &[u8], out: &mut Vec<u8>) {
    varint(tag << 3 | 2, out);
    varint(body.len() as u64, out);
    out.extend(body);
}
fn building_tile(ring: &[[i64; 2]], height: u64) -> Vec<u8> {
    let mut geom = vec![];
    let zz = |v: i64| ((v << 1) ^ (v >> 63)) as u64;
    let (mut px, mut py) = (0, 0);
    for (i, p) in ring.iter().enumerate() {
        match i {
            0 => varint(1 << 3 | 1, &mut geom),
            1 => varint((ring.len() as u64 - 1) << 3 | 2, &mut geom),
            _ => {}
        }
        varint(zz(p[0] - px), &mut geom);
        varint(zz(p[1] - py), &mut geom);
        (px, py) = (p[0], p[1]);
    }
    varint(1 << 3 | 7, &mut geom);
    let mut feat = vec![];
    field(2, &[0, 0], &mut feat);
    feat.extend([3 << 3, 3]);
    field(4, &geom, &mut feat);
    let mut val = vec![5 << 3];
    varint(height, &mut val);
    let mut layer = vec![];
    field(1, b"building", &mut layer);
    field(2, &feat, &mut layer);
    field(3, b"render_height", &mut layer);
    field(4, &val, &mut layer);
    let mut tile = vec![];
    field(3, &layer, &mut tile);
    tile
}

#[test]
fn 타일에서_건물을_읽고_경계에서_자른다() {
    // 오른쪽 경계(4096)를 60만큼 넘는 건물
    let bytes = building_tile(&[[3996, 2000], [4156, 2000], [4156, 2100], [3996, 2100]], 40);
    let layers = mvt::decode(&bytes, &["building"]).unwrap();
    assert_eq!(layers[0].num(&layers[0].features[0], "render_height"), Some(40.0));

    let (tx, ty) = (13968u32, 6347u32);
    let c = tile_to_lonlat(tx as f64 + 0.99, ty as f64 + 0.5, 14);
    let mut b = SceneBuilder::new(c[1], c[0], 300.0);
    assert!(b.vector_tiles().contains(&(tx, ty)));
    b.add_vector(tx, ty, &bytes).unwrap();
    let s = b.build();
    assert!(!s.has_terrain, "지형 타일이 없으면 평지");
    assert_eq!(s.buildings.len(), 1);
    // 타일 한 칸 = 약 1939.9/4096 m
    let unit = 40_075_016.0 * c[1].to_radians().cos() / 16384.0 / 4096.0;
    close(s.buildings[0].area, 100.0 * 100.0 * unit * unit, 12.0, "잘린 넓이");
    close(s.buildings[0].height(), 40.0, 1e-9, "높이");
    assert!(s.buildings[0].height_known);
}

#[test]
fn 깨진_타일은_오류로_알린다() {
    let bytes = building_tile(&[[0, 0], [100, 0], [100, 100]], 40);
    for cut in 1..bytes.len() {
        assert!(mvt::decode(&bytes[..cut], &["building"]).is_err(), "{cut}바이트에서 잘림");
    }
}

#[test]
fn glb_머리말이_올바르다() {
    let s = flat(&[([-10.0, -10.0, 10.0, 10.0], 20.0)]);
    let g = glb::export(&s, &[]);
    assert_eq!(&g[..4], b"glTF");
    assert_eq!(u32::from_le_bytes(g[8..12].try_into().unwrap()) as usize, g.len());
    if let Ok(path) = std::env::var("GLB_OUT") {
        std::fs::write(path, g).unwrap();
    }
}

#[test]
fn 고도_자료에서_건물만_걷어낸다() {
    // 동쪽으로 올라가는 비탈 + 폭 60 m짜리 건물 흔적 30 m
    let n = 101;
    let slope = |i: usize| i as f32 * 0.8;
    let mut h: Vec<f32> = (0..n * n).map(|k| slope(k % n)).collect();
    for j in 40..46 {
        for i in 40..46 {
            h[j * n + i] += 30.0;
        }
    }
    let out = engine_core::terrain::remove_buildings(&h, n, 7);
    // 자료 가장자리 r칸은 바깥을 몰라 낮게 나올 수 있다 (화면 밖 여유 구역에 해당)
    for k in (0..n * n).filter(|k| (7..n - 7).contains(&(k % n))) {
        assert!((out[k] - slope(k % n)).abs() <= 0.81, "비탈이 {}만큼 틀어짐", out[k] - slope(k % n));
    }
}

#[test]
fn 건축물대장_건물은_높이_층수_기본값_순으로_세운다() {
    let sq = |k: f64| {
        let (x, y, d) = (126.9780 + k * 0.001, 37.5665, 0.0001);
        format!("[[[{},{}],[{},{}],[{},{}],[{},{}],[{},{}]]]", x - d, y - d, x + d, y - d, x + d, y + d, x - d, y + d, x - d, y - d)
    };
    let text = format!(
        r#"[{{"geometry":{{"type":"Polygon","coordinates":{}}},"properties":{{"height":"31.5","grnd_flr":"9"}}}},
        {{"geometry":{{"type":"MultiPolygon","coordinates":[{}]}},"properties":{{"height":0,"grnd_flr":10}}}},
        {{"geometry":{{"type":"Polygon","coordinates":{}}},"properties":{{"height":null}}}},
        {{"geometry":null,"properties":{{}}}}]"#,
        sq(0.0), sq(1.0), sq(2.0)
    );
    let mut b = SceneBuilder::new(SEOUL.0, SEOUL.1, 300.0);
    assert_eq!(b.add_official(&text).unwrap(), 3);
    let s = b.build();
    let mut h: Vec<f64> = s.buildings.iter().map(|b| b.height()).collect();
    h.sort_by(f64::total_cmp);
    assert_eq!(h.len(), 3);
    close(h[0], 5.0, 1e-9, "모르는 높이");
    close(h[1], 31.5, 1e-9, "대장 높이");
    close(h[2], 10.0 * engine_core::FLOOR_HEIGHT, 1e-9, "층수로 어림");
    assert!(SceneBuilder::new(SEOUL.0, SEOUL.1, 300.0).add_official("오류").is_err());
}

#[test]
fn 바다는_해수면으로_낮춘다() {
    let mut t = Terrain { n: 121, half: 600.0, step: 10.0, h: vec![7.0; 121 * 121], min: 7.0, max: 7.0 };
    t.flatten(&rect(0.0, -600.0, 600.0, 600.0));
    close(t.height(300.0, 0.0), 0.0, 1e-6, "바다");
    close(t.height(-300.0, 0.0), 7.0, 1e-6, "땅");
}

#[test]
fn 건물_안의_가게와_대장의_이름을_찾는다() {
    let (lat, lon) = (37.5235, 126.9255);
    let mut b = SceneBuilder::new(lat, lon, 300.0);
    let d = 0.0003;
    let ring = [[lon - d, lat - d], [lon + d, lat - d], [lon + d, lat + d], [lon - d, lat + d], [lon - d, lat - d]];
    let n = b
        .add_official(&format!(
            r#"[{{"geometry":{{"type":"Polygon","coordinates":[{ring:?}]}},"properties":{{"height":"30","bld_nm":" 시험아파트 ","dong_nm":101,"usability":"02001"}}}}]"#
        ))
        .unwrap();
    assert_eq!(n, 1);
    let vector = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/sample/13968-6347.pbf")).unwrap();
    b.add_vector(13968, 6347, &vector).unwrap();
    let s = b.build();
    let info = s.buildings[0].info.as_ref().unwrap();
    assert_eq!((info.name.as_str(), info.dong.as_str(), info.usage.as_str()), ("시험아파트", "101", "02001"));
    // 기본 자료로 세운 건물들에서
    let mut b = SceneBuilder::new(lat, lon, 300.0);
    b.add_vector(13968, 6347, &vector).unwrap();
    let s = b.build();
    assert!(s.spots.len() > 100, "{}", s.spots.len());
    assert!(s.spots.iter().all(|p| p.class != "bus"), "버스 정류장은 건물 안의 곳이 아니다");
    // 안쪽 점은 정말 안에 있고, 찾은 곳은 모두 건물 둘레 1.5 m 안에 있다
    let mut found = 0;
    for (i, b) in s.buildings.iter().enumerate() {
        assert!(point_in_rings(b.inside(), &b.rings), "{i}");
        for p in s.spots_in(i) {
            found += 1;
            assert!(p.at[0] > b.bbox[0] - 1.5 && p.at[0] < b.bbox[2] + 1.5 && p.at[1] > b.bbox[1] - 1.5 && p.at[1] < b.bbox[3] + 1.5);
        }
    }
    assert!(found > 20, "{found}");
}
