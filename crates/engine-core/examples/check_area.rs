//! 실제 타일로 만든 장면에서 두 분석 방법을 견주고 걸린 시간을 잰다.
//! cargo run --release --example check_area -- 타일폴더 위도 경도 반경
use engine_core::geo::point_in_rings;
use engine_core::scene::{Scene, SceneBuilder};
use engine_core::shade::sun_samples;
use engine_core::sun::Date;
use std::time::Instant;

fn load(dir: &str, lat: f64, lon: f64, r: f64, dem: bool) -> Scene {
    let mut b = SceneBuilder::new(lat, lon, r);
    for (x, y) in b.vector_tiles() {
        b.add_vector(x, y, &std::fs::read(format!("{dir}/{x}-{y}.pbf")).unwrap()).unwrap();
    }
    for (x, y) in b.dem_tiles() {
        if dem {
            b.add_dem(x, y, &std::fs::read(format!("{dir}/{x}-{y}.png")).unwrap()).unwrap();
        }
    }
    b.build()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (lat, lon, r) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let date = Date { year: 2026, month: 12, day: 22 };
    for dem in [true, false] {
        let t = Instant::now();
        let s = load(&a[1], lat, lon, r, dem);
        let build = t.elapsed();
        let t = Instant::now();
        let h = s.heatmap(date, 480, 960);
        let heat = t.elapsed();
        let sun = sun_samples(&s, date);
        let c = 2.0 * s.half / h.n as f64;
        let (mut diff, mut bias, mut worst, mut count) = (0.0, 0.0, 0, 0);
        for j in (0..h.n).step_by(23) {
            for i in (0..h.n).step_by(19) {
                let (x, z) = (-s.half + (i as f64 + 0.5) * c, -s.half + (j as f64 + 0.5) * c);
                if x.abs().max(z.abs()) > s.radius || s.buildings.iter().any(|b| point_in_rings([x, z], &b.rings)) {
                    continue;
                }
                let p = [x, s.terrain.height(x, z), z];
                let d = h.minutes[j * h.n + i] as i32 - s.exposure(p, [0.0, 1.0, 0.0], &sun).total_8_16;
                diff += d.abs() as f64;
                bias += d as f64;
                worst = worst.max(d.abs());
                count += 1;
            }
        }
        let n = count as f64;
        println!(
            "지형 {dem}: 고도 {:.1}~{:.1} m, 건물 {}채, 4시간 이상 {:.0}%, 만들기 {build:.0?}, 일조 지도 {heat:.0?} ({}칸), 광선과 비교 {count}점 평균 차이 {:.1}분 (치우침 {:.1}, 최대 {worst})",
            s.terrain.min, s.terrain.max, s.buildings.len(), s.sunny_share(&h, 240) * 100.0, h.n * h.n, diff / n, bias / n
        );
        if dem {
            for (x, z) in [(-450.0, -450.0), (-300.0, -300.0), (-200.0, -350.0), (-400.0, -100.0), (0.0, -450.0)] {
                let e = s.exposure([x, s.terrain.height(x, z), z], [0.0, 1.0, 0.0], &sun);
                println!("  ({x},{z}) 고도 {:.1} 합계 {}분 {:?}", s.terrain.height(x, z), e.total_8_16, e.spans);
            }
        }
    }
}
