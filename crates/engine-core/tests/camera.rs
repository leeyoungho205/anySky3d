use engine_core::camera::*;

const MAP: Camera = Camera { look: None, target: [120.0, 20.0, -80.0], yaw: 340.0, pitch: 42.0, dist: 1500.0, aspect: 1.6 };

fn sky(aspect: f64, alt: f64) -> Camera {
    let look = Look { eye: [10.0, 31.6, 5.0], fov: 46.0, roll: 0.0, near: NEAR };
    Camera { look: Some(look), target: [0.0; 3], yaw: 118.0, pitch: -alt, dist: 0.0, aspect }
}
fn gap(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

#[test]
fn 나는_길의_양_끝은_지도와_하늘_그대로다() {
    for aspect in [0.46, 1.0, 1.6, 2.2] {
        let (map, sky) = (Camera { aspect, ..MAP }, sky(aspect, 12.0));
        for (s, want) in [(0.0, &map), (1.0, &sky)] {
            let c = between(&map, &sky, s, 40.0);
            assert!(gap(c.eye(), want.eye()) < 1e-6, "{aspect} {s}");
            assert!(gap(c.axes().2, want.axes().2) < 1e-9 && gap(c.axes().0, want.axes().0) < 1e-9);
            assert!((c.tan_half() - want.tan_half()).abs() < 1e-9, "{aspect} {s}: {} {}", c.tan_half(), want.tan_half());
        }
    }
}

#[test]
fn 나는_동안_끊기지_않고_서는_자리를_바라본다() {
    let sky = sky(1.6, 12.0);
    let spot = sky.eye();
    let (mut old, mut far) = (between(&MAP, &sky, 0.0, 40.0), f64::MAX);
    for i in 1..=200 {
        let s = i as f64 / 200.0;
        let c = between(&MAP, &sky, s, 40.0);
        let d = gap(c.eye(), spot);
        // 한 걸음(1/200)에 남은 거리의 8%보다 많이 뛰거나 3° 넘게 돌지 않는다
        assert!(gap(c.eye(), old.eye()) < 2.0 + d * 0.08, "{s}: {}", gap(c.eye(), old.eye()));
        assert!(dot(c.axes().2, old.axes().2) > 3f64.to_radians().cos(), "{s}");
        assert!(c.eye()[1] >= spot[1] - 1e-6, "땅속으로 들어간다: {s}");
        assert!(d < far + 1e-6, "멀어졌다: {s}");
        // 내려앉는 동안에는 서는 자리가 화면 안에 있다
        if (0.2..0.7).contains(&s) {
            let m = c.view_proj(900.0);
            let r = |i: usize| m[i] * spot[0] + m[4 + i] * spot[1] + m[8 + i] * spot[2] + m[12 + i];
            assert!(r(3) > 0.0 && (r(0) / r(3)).abs() < 0.9 && (r(1) / r(3)).abs() < 0.9, "{s}");
        }
        (old, far) = (c, d);
    }
}

#[test]
fn 돌_때는_가까운_쪽으로_돈다() {
    let c = between(&Camera { yaw: 350.0, ..MAP }, &Camera { yaw: 20.0, ..sky(1.6, 0.0) }, 0.375, 40.0);
    let yaw = c.yaw.rem_euclid(360.0);
    assert!((yaw - 5.0).abs() < 0.1, "{yaw}");
}
