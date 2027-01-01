//! 바닷가에 설 자리 찾기: shore <타일 폴더> <위도> <경도> → 동쪽으로 가며 땅의 높이
use engine_core::{far, scene::SceneBuilder};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (lat, lon) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let mut b = SceneBuilder::new(lat, lon, 600.0);
    let f = engine_core::geo::Frame::new(lat, lon);
    if a.len() > 4 {
        println!("{:?}\n{:?}\n{:?}", b.vector_tiles(), b.dem_tiles(), far::far_tiles(&f));
        return;
    }
    for (x, y) in b.vector_tiles() {
        b.add_vector(x, y, &std::fs::read(format!("{}/{x}-{y}.pbf", a[1])).unwrap()).unwrap();
    }
    for (x, y) in b.dem_tiles() {
        b.add_dem(x, y, &std::fs::read(format!("{}/{x}-{y}.png", a[1])).unwrap()).unwrap();
    }
    let s = b.build();
    for z in [-60.0, -30.0, 0.0, 30.0] {
        for x in (0..16).map(|i| i as f64 * 15.0) {
            print!("{:5.1}", s.terrain.height(x, z));
        }
        println!("   북 {} m", -z);
    }
    for (x, z) in [(60.0, 0.0), (75.0, 0.0), (90.0, 0.0), (75.0, -30.0)] {
        println!("({x}, {z}) → {:?}", s.frame.to_lonlat(x, z));
    }
}
