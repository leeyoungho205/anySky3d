//! 이어지는 지도 조각: 이웃과 높이가 맞고, 정밀한 장면과 같은 건물을 담는지 여의도 자료로 확인한다.
use engine_core::camera::{in_view, Camera};
use engine_core::chunk::{self, around, chunk_frame, height_in, N, PACK};
use engine_core::geo::{lonlat_to_tile, Frame};
use engine_core::scene::SceneBuilder;
use engine_core::terrain::DemTile;
use std::collections::HashMap;

const TILES: [(u32, u32); 4] = [(13968, 6346), (13968, 6347), (14063, 6337), (14063, 6338)];
fn read(x: u32, y: u32, ext: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../data/sample/{x}-{y}.{ext}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn dems(t: &[(u32, u32)]) -> HashMap<(u32, u32), DemTile> {
    t.iter().map(|&(x, y)| ((x, y), DemTile::from_png(&read(x, y, "png")).unwrap())).collect()
}

#[test]
fn neighbours_meet_without_a_step() {
    for (a, b) in [((13968, 6346), (13968, 6347)), ((14063, 6337), (14063, 6338)), ((14063, 6337), (14064, 6337))] {
        let d = dems(&if a.0 > 14000 { vec![(14063, 6337), (14063, 6338), (14064, 6337), (14064, 6338)] } else { vec![a, b] });
        let make = |t: (u32, u32)| chunk::build(t.0, t.1, &read(t.0, t.1, "pbf"), &d).unwrap();
        let (p, q) = (make(a), make(b));
        let down = a.0 == b.0;
        // 양 끝은 이웃 타일이 시험 자료에 없어 늘여 쓴 값이 섞이므로 뺀다
        let worst = (10..N - 10)
            .map(|k| if down { (p.heights[(N - 1) * N + k], q.heights[k]) } else { (p.heights[k * N + N - 1], q.heights[k * N]) })
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1.0, "{a:?}-{b:?}: {worst} m");
    }
}

#[test]
fn chunk_matches_the_precise_scene() {
    let t = lonlat_to_tile(129.0331, 37.69183, 14);
    let (x, y) = (t[0] as u32, t[1] as u32);
    assert!(TILES.contains(&(x, y)) || x == 14063 || x == 14064);
    let mut b = SceneBuilder::new(37.69183, 129.0331, 300.0);
    let need = b.vector_tiles();
    for &(x, y) in &need {
        b.add_vector(x, y, &read(x, y, "pbf")).unwrap();
        b.add_dem(x, y, &read(x, y, "png")).unwrap();
    }
    let s = b.build();
    let d = dems(&need);
    let mut found = 0;
    let mut worst = 0.0f64;
    for &(x, y) in &need {
        let c = chunk::build(x, y, &read(x, y, "pbf"), &d).unwrap();
        // 셰이더와 같은 식으로 건물 가운데를 되살린다
        let mut ids: Vec<u32> = c.buildings.vertices.iter().map(|v| v.id as u32).collect();
        ids.dedup();
        let off = s.frame.to_local(c.frame.lon0, c.frame.lat0);
        let at = |v: u32| (v as f64 / 2047.5 - 1.0) * PACK;
        let centers: Vec<[f64; 2]> = ids.iter().map(|i| [at(i / 4096) + off[0], at(i % 4096) + off[1]]).collect();
        found += s.buildings.iter().filter(|b| centers.iter().any(|p| (p[0] - b.center()[0]).hypot(p[1] - b.center()[1]) < 1.0)).count();
        for k in 0..400 {
            let (px, pz) = ((k % 20) as f64 * 60.0 - 570.0, (k / 20) as f64 * 60.0 - 570.0);
            let ll = s.frame.to_lonlat(px, pz);
            if let Some(h) = height_in(x, y, &c.heights, ll[0], ll[1]) {
                worst = worst.max((h - s.terrain.height(px, pz)).abs());
            }
        }
        // 지붕 목록은 (높이, 점 수, 점…)으로 딱 떨어진다
        let mut i = 0;
        while i < c.roofs.len() {
            i += 2 + c.roofs[i + 1] as usize * 2;
        }
        assert_eq!(i, c.roofs.len());
    }
    assert!(s.buildings.len() > 20 && found >= s.buildings.len(), "{found}/{}", s.buildings.len());
    assert!(worst < 8.0, "{worst} m");
}

#[test]
fn nearest_chunks_come_first() {
    let f = Frame::new(37.5235, 126.9255);
    let v = around(&f, 2500.0, -1200.0, 1500.0);
    let ll = f.to_lonlat(2500.0, -1200.0);
    let t = lonlat_to_tile(ll[0], ll[1], 14);
    assert_eq!(v[0], (t[0] as u32, t[1] as u32));
    assert!((4..=9).contains(&v.len()));
    assert!(height_in(v[1].0, v[1].1, &vec![0.0; N * N], ll[0], ll[1]).is_none());
    assert!((chunk_frame(v[0].0, v[0].1).lat0 - ll[1]).abs() < 0.02);
}

#[test]
fn only_visible_chunks_are_drawn() {
    let c = Camera { look: None, target: [0.0; 3], yaw: 0.0, pitch: 30.0, dist: 1000.0, aspect: 1.6 };
    let vp = c.view_proj(900.0);
    assert!(in_view(&vp, [0.0; 3], 10.0));
    assert!(!in_view(&vp, [0.0, 0.0, 4000.0], 1500.0), "뒤쪽");
    assert!(in_view(&vp, [0.0, 0.0, 4000.0], 4000.0), "커서 걸친다");
    assert!(!in_view(&vp, [-5000.0, 0.0, 0.0], 1000.0), "왼쪽 바깥");
}
