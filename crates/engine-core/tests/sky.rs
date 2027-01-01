//! 해·달·별 계산을 PyEphem과 korean_lunar_calendar로 만든 정답표와 견준다.
use engine_core::{sky::*, sun::Date};
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("fixtures/sky.json")).unwrap()
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn date(r: &Value) -> Date {
    Date { year: f(&r["y"]) as i32, month: f(&r["m"]) as u32, day: f(&r["d"]) as u32 }
}
/// 두 방향 사이의 각(°)
fn sep(a: (f64, f64), b: &Value) -> f64 {
    let (p, q) = (dir(a.0, a.1), dir(f(&b[0]), f(&b[1])));
    let d: f64 = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
    (d / 2.0).asin().to_degrees() * 2.0
}

#[test]
fn positions_match_ephem() {
    let mut worst = [0.0f64; 8];
    let (mut lit, mut dist, mut mag) = (0.0f64, 0.0f64, [0.0f64; 5]);
    for r in data()["pos"].as_array().unwrap() {
        let s = Sky::new(f(&r["lat"]), f(&r["lon"]), Time::kst(date(r), f(&r["min"])));
        let (sun, moon) = (s.sun(), s.moon());
        let mut put = |i: usize, e: f64| worst[i] = worst[i].max(e);
        put(0, sep((sun.az, sun.true_alt), &r["Sun"]));
        put(1, sep((moon.az, moon.true_alt), &r["Moon"]));
        for (i, n) in ["Mercury", "Venus", "Mars", "Jupiter", "Saturn"].iter().enumerate() {
            let p = s.planet(i);
            put(2 + i, sep((p.az, p.true_alt), &r[*n]));
            mag[i] = mag[i].max((p.mag - f(&r[*n][2])).abs());
        }
        put(7, sep(s.star(279.2347, 38.7837), &r["Vega"]));
        lit = lit.max((s.moon_lit() * 100.0 - f(&r["illum"])).abs());
        dist = dist.max((moon.dist - f(&r["dist"])).abs());
    }
    println!("최대 오차(°) 해 달 수 금 화 목 토 베가: {worst:.4?}\n밝은 비율 {lit:.3}%p, 달 거리 {dist:.0} km, 등급 {mag:.2?}");
    assert!(worst[0] < 0.02 && worst[1] < 0.02, "{worst:?}");
    assert!(worst[2..7].iter().all(|e| *e < 0.25), "{worst:?}");
    assert!(worst[7] < 0.03, "{worst:?}");
    assert!(lit < 0.5);
}

#[test]
fn rise_and_set_match_ephem() {
    let (mut sun, mut moon, mut tw) = (0.0f64, 0.0f64, 0.0f64);
    for r in data()["days"].as_array().unwrap() {
        let e = events(f(&r["lat"]), f(&r["lon"]), date(r), 0.0, 1440.0);
        sun = sun.max((e.sunrise.unwrap().minute - f(&r["sunrise"])).abs()).max((e.sunset.unwrap().minute - f(&r["sunset"])).abs());
        tw = tw.max((e.dawn[0].unwrap() - f(&r["civil"])).abs()).max((e.dawn[2].unwrap() - f(&r["astro"])).abs());
        for (k, v) in [("moonrise", e.moonrise), ("moonset", e.moonset)] {
            let want = f(&r[k]);
            // 달은 하루 50분씩 늦어져 뜨거나 지지 않는 날이 있다
            match v {
                Some(v) => moon = moon.max((v.minute - want).abs()),
                None => assert!(want > 1438.0, "{k} {want}"),
            }
        }
    }
    println!("최대 오차(분) 해 {sun:.2}, 박명 {tw:.2}, 달 {moon:.2}");
    assert!(sun < 0.5 && tw < 0.5 && moon < 0.7);
}

#[test]
fn new_moons_match_ephem() {
    let mut worst = 0.0f64;
    for v in data()["newmoon"].as_array().unwrap() {
        worst = worst.max((phase_near(f(v) + 3.0, 0.0) - f(v)).abs() * 1440.0);
    }
    println!("삭 최대 오차 {worst:.2}분");
    assert!(worst < 3.0);
}

#[test]
fn lunar_calendar_matches() {
    let d = data();
    let rows = d["lunar"].as_array().unwrap();
    let bad: Vec<_> = rows
        .iter()
        .filter_map(|r| {
            let v: Vec<i64> = r.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
            let l = lunar(Date { year: v[0] as i32, month: v[1] as u32, day: v[2] as u32 });
            let got = [l.year as i64, l.month as i64, l.day as i64, l.leap as i64];
            (got != v[3..]).then(|| format!("{:?} → {got:?}, 정답 {:?}", &v[..3], &v[3..]))
        })
        .collect();
    println!("음력 불일치 {}/{}\n{}", bad.len(), rows.len(), bad.join("\n"));
    assert!(bad.len() * 200 < rows.len());
}

#[test]
fn polaris_stands_at_latitude_and_stars_turn_left() {
    let d = Date { year: 2027, month: 1, day: 1 };
    let at = |m: f64| Sky::new(37.5, 127.0, Time::kst(d, m));
    for m in [0.0, 400.0, 900.0] {
        let (az, alt) = at(m).star(37.95, 89.264);
        assert!((alt - 37.5).abs() < 1.0 && (az < 1.5 || az > 358.5), "{az} {alt}");
    }
    // 북극 위쪽(자오선)의 별은 서쪽, 즉 북쪽을 볼 때 왼쪽으로 간다: 시계 반대 방향
    let (ra, _) = (0..3600).map(|i| i as f64 / 10.0).map(|ra| (ra, at(0.0).star(ra, 70.0))).max_by(|a, b| a.1 .1.total_cmp(&b.1 .1)).unwrap();
    let (az, _) = at(60.0).star(ra, 70.0);
    assert!(az > 270.0 && az < 355.0, "{az}");
}

#[test]
fn skyline_follows_buildings_and_far_horizon() {
    use engine_core::{atmosphere::*, far::*, geo::Frame, scene::{make_building, Scene}, terrain::Terrain};
    let (frame, t) = (Frame::new(37.5, 127.0), Terrain::flat(600.0));
    // 동쪽 100 m에 높이 50 m, 남북 100 m인 벽
    let b = make_building(vec![vec![[100.0, -50.0], [120.0, -50.0], [120.0, 50.0], [100.0, 50.0]]], 50.0, 0.0, &t, 300.0, 600.0).unwrap();
    let s = Scene::from_buildings(Frame::new(37.5, 127.0), 300.0, t, vec![b]);
    let eye = [0.0, 1.6, 0.0];
    let k = Skyline::new(eye, Some(&s), None, &[]);
    let want = (48.4f64 / 100.0).atan().to_degrees();
    assert!((k.at(90.0) - want).abs() < 0.3, "{} {want}", k.at(90.0));
    assert!(k.at(270.0).abs() < 0.3, "{}", k.at(270.0));
    // 타일이 없으면 먼 곳은 바다: 높은 곳에 설수록 지평선이 내려간다
    let sea = FarTerrain::new(&frame, &Default::default());
    let dip = Skyline::new([0.0, 300.0, 0.0], None, Some(&sea), &[]).at(45.0);
    assert!((-1.1..-0.4).contains(&dip), "{dip}");
    // 어두울수록, 달이 없을수록 어두운 별까지 보인다
    assert!(limiting_magnitude(-20.0, 0.0, -10.0) > 5.5 && limiting_magnitude(10.0, 0.0, -10.0) < -2.0);
    assert!(limiting_magnitude(-20.0, 1.0, 60.0) < limiting_magnitude(-20.0, 0.1, 60.0));
}

#[test]
fn star_day_matches_direct_search() {
    let (lat, lon, d) = (37.5665, 126.978, Date { year: 2027, month: 1, day: 1 });
    let alt = |ra: f64, dec: f64, m: f64| {
        let a = Sky::new(lat, lon, Time::kst(d, m)).star(ra, dec).1;
        a + refraction(a)
    };
    // 시리우스, 베텔게우스, 베가, 안타레스
    for (ra, dec) in [(101.287, -16.716), (88.793, 7.407), (279.235, 38.784), (247.352, -26.432)] {
        let now = Sky::new(lat, lon, Time::kst(d, 1440.0));
        let s = star_day(lat, lon, d, now.of_date(from_radec(ra, dec)), 1440.0).unwrap();
        assert!(!s.always && (s.top.minute - 1440.0).abs() <= 719.0);
        let c = crossings(s.top.minute - 718.0, s.top.minute + 718.0, 10.0, |m| alt(ra, dec, m));
        let (up, down) = (c.iter().find(|c| c.1).unwrap().0, c.iter().find(|c| !c.1).unwrap().0);
        assert!((up - s.rise.unwrap().minute).abs() < 0.2 && (down - s.set.unwrap().minute).abs() < 0.2, "{ra}: {up} {down} {s:?}");
        let best = (-60..=60).map(|k| s.top.minute + k as f64).max_by(|a, b| alt(ra, dec, *a).total_cmp(&alt(ra, dec, *b))).unwrap();
        assert!((best - s.top.minute).abs() <= 1.0 && (alt(ra, dec, best) - s.top.alt).abs() < 0.05);
    }
    let now = Sky::new(lat, lon, Time::kst(d, 1440.0));
    let day = |ra, dec| star_day(lat, lon, d, now.of_date(from_radec(ra, dec)), 1440.0);
    // 북두칠성의 두베는 지지 않고, 남십자자리의 아크룩스는 뜨지 않는다
    assert!(day(165.93, 61.75).unwrap().always && day(186.65, -63.1).is_none());
}

#[test]
fn locked_camera_turns_with_the_sky() {
    use engine_core::camera::{dot, Camera, Look};
    let d = Date { year: 2027, month: 1, day: 1 };
    let at = |m: f64| Sky::new(37.5, 127.0, Time::kst(d, m));
    let look = |roll| Some(Look { eye: [0.0; 3], fov: 60.0, roll, near: 0.3 });
    let mut c = Camera { look: look(0.0), target: [0.0; 3], yaw: 30.0, pitch: -40.0, dist: 1.0, aspect: 1.5 };
    let (r, _, f) = c.axes();
    let (er, ef) = (at(1200.0).to_equator(r), at(1200.0).to_equator(f));
    let star = at(1200.0).to_equator(dir(50.0, 30.0));
    let seen = |c: &Camera, m: f64| {
        let (v, (r, u, f)) = (apply(&at(m).equator_matrix(), star), c.axes());
        [dot(v, r), dot(v, u), dot(v, f)]
    };
    let was = seen(&c, 1200.0);
    for m in [1300.0, 1600.0, 2000.0] {
        let e = at(m).equator_matrix();
        let (yaw, alt, roll) = Camera::from_axes(apply(&e, er), apply(&e, ef));
        (c.yaw, c.pitch, c.look) = (yaw, -alt, look(roll));
        assert!(roll.abs() > 5.0);
        for (a, b) in seen(&c, m).iter().zip(was) {
            assert!((a - b).abs() < 1e-9, "별이 화면에서 움직였다: {a} {b}");
        }
    }
}
