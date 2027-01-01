//! 수십 km 밖의 산과 바다, 그리고 한 자리에서 본 지평선 윤곽.

use crate::geo::{lonlat_to_tile, tiles_covering, Frame};
use crate::mesh::{Mesh, Vertex, ID_TERRAIN};
use crate::scene::Scene;
use crate::sky::azalt;
use crate::terrain::DemTile;
use std::collections::HashMap;

pub const FAR_ZOOM: u32 = 10;
pub const FAR_RADIUS: f64 = 36_000.0;
const NEAR: f64 = 600.0;
const AZ: usize = 720;
const RINGS: usize = 120;
const SUB: usize = 3;

/// 지구가 둥글어 멀수록 내려가 보이는 높이(m). 빛이 대기에서 휘는 만큼(표준 7/6배)을 포함한다.
fn drop(d: f64) -> f64 {
    d * d / (2.0 * 6_371_000.0 * 7.0 / 6.0)
}

pub fn far_tiles(frame: &Frame) -> Vec<(u32, u32)> {
    tiles_covering(frame, FAR_RADIUS, FAR_ZOOM)
}

/// 중심에서 부챗살처럼 뻗은 격자의 해발 높이
pub struct FarTerrain {
    /// 부챗살의 가운데
    pub frame: Frame,
    dist: Vec<f64>,
    h: Vec<f32>,
}

impl FarTerrain {
    /// 빠진 타일은 바다(0 m)로 둔다
    pub fn new(frame: &Frame, tiles: &HashMap<(u32, u32), DemTile>) -> Self {
        let n = RINGS * SUB;
        let at = |i: usize| NEAR * (FAR_RADIUS / NEAR).powf(i as f64 / (n - 1) as f64);
        let dist: Vec<f64> = (0..RINGS).map(|r| at(r * SUB + SUB - 1)).collect();
        let mut h = vec![0.0f32; RINGS * AZ];
        for a in 0..AZ {
            let (s, c) = (a as f64 / AZ as f64 * std::f64::consts::TAU).sin_cos();
            for r in 0..RINGS {
                // 산등성이를 놓치지 않도록 사이 점들의 최댓값을 쓴다
                h[r * AZ + a] = (0..SUB)
                    .map(|k| {
                        let d = at(r * SUB + k);
                        let [lon, lat] = frame.to_lonlat(s * d, -c * d);
                        let t = lonlat_to_tile(lon, lat, FAR_ZOOM);
                        tiles.get(&(t[0] as u32, t[1] as u32)).map_or(0.0, |d| d.sample(t[0].fract(), t[1].fract())).max(0.0)
                    })
                    .fold(0.0, f32::max);
            }
        }
        FarTerrain { frame: *frame, dist, h }
    }

    fn pos(&self, r: usize, a: usize) -> [f64; 3] {
        let (s, c) = ((a % AZ) as f64 / AZ as f64 * std::f64::consts::TAU).sin_cos();
        let d = self.dist[r];
        [s * d, self.h[r * AZ + a % AZ] as f64 - drop(d), -c * d]
    }

    /// uv = (해발 높이, 거리)
    pub fn mesh(&self) -> Mesh {
        let mut m = Mesh::default();
        for r in 0..RINGS {
            for a in 0..AZ {
                let p = self.pos(r, a);
                let (q, s) = (self.pos(r, a + 1), self.pos((r + 1).min(RINGS - 1), a));
                let w = self.pos(r.saturating_sub(1), a);
                let e = self.pos(r, a + AZ - 1);
                let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                let n = crate::camera::norm(crate::camera::cross(sub(q, e), sub(s, w)));
                let n = if n[1] < 0.0 { n.map(|v| -v) } else { n };
                m.vertices.push(Vertex::new(p, n, [self.h[r * AZ + a], self.dist[r] as f32], ID_TERRAIN, 0));
            }
        }
        for r in 0..RINGS - 1 {
            for a in 0..AZ {
                let b = (a + 1) % AZ;
                let (p, q, s, t) = ((r * AZ + a) as u32, (r * AZ + b) as u32, ((r + 1) * AZ + a) as u32, ((r + 1) * AZ + b) as u32);
                m.indices.extend([p, q, s, q, t, s]);
            }
        }
        m
    }
}

const BINS: usize = 1440;

/// 방위별로 하늘이 시작되는 고도(°)
pub struct Skyline(Vec<f32>);

impl Skyline {
    pub fn flat() -> Self {
        Skyline(vec![0.0; BINS])
    }

    /// roofs: 장면 둘레 지도 조각의 지붕 윤곽. (높이, 점 수, 점 x·z…)의 반복과 그 조각의 위치
    pub fn new(eye: [f64; 3], scene: Option<&Scene>, far: Option<&FarTerrain>, roofs: &[([f64; 2], &[f32])]) -> Self {
        let mut s = Skyline(vec![-3.0; BINS]);
        if let Some(f) = far {
            // 먼 지형의 가운데는 걸어온 만큼 어긋나 있다. 정밀한 장면이 맡은 자리는 뺀다.
            let (o, half) = scene.map_or(([0.0; 2], 0.0), |s| (s.frame.to_local(f.frame.lon0, f.frame.lat0), s.half));
            let at = |r: usize, a: usize| {
                let p = f.pos(r, a);
                [p[0] + o[0], p[1], p[2] + o[1]]
            };
            let near = |p: [f64; 3]| p[0].abs().max(p[2].abs()) < half;
            for r in 0..RINGS {
                for a in 0..AZ {
                    let (p, q) = (at(r, a), at(r, a + 1));
                    if !near(p) && !near(q) {
                        s.edge(eye, p, q);
                    }
                }
            }
        } else {
            s.0.fill(0.0);
        }
        if let Some(sc) = scene {
            let t = &sc.terrain;
            let p = |i: usize, j: usize| {
                let (x, z) = (-t.half + i as f64 * t.step, -t.half + j as f64 * t.step);
                [x, t.h[j * t.n + i] as f64, z]
            };
            for j in 0..t.n {
                for i in 0..t.n {
                    if i + 1 < t.n {
                        s.edge(eye, p(i, j), p(i + 1, j));
                    }
                    if j + 1 < t.n {
                        s.edge(eye, p(i, j), p(i, j + 1));
                    }
                }
            }
            for b in &sc.buildings {
                for ring in &b.rings {
                    for k in 0..ring.len() {
                        let (a, c) = (ring[k], ring[(k + 1) % ring.len()]);
                        s.edge(eye, [a[0], b.top, a[1]], [c[0], b.top, c[1]]);
                    }
                }
            }
        }
        let half = scene.map_or(0.0, |s| s.half);
        for (o, list) in roofs {
            let mut i = 0;
            while i + 1 < list.len() {
                let (top, n) = (list[i] as f64, list[i + 1] as usize);
                let at = |k: usize| [list[i + 2 + k * 2] as f64 + o[0], top, list[i + 3 + k * 2] as f64 + o[1]];
                // 장면 안의 건물은 위에서 이미 보았다
                let (lo, hi) = (0..n).map(at).fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[2])], [h[0].max(p[0]), h[1].max(p[2])]));
                if ((lo[0] + hi[0]) / 2.0).abs().max(((lo[1] + hi[1]) / 2.0).abs()) > half {
                    for k in 0..n {
                        s.edge(eye, at(k), at((k + 1) % n));
                    }
                }
                i += 2 + n * 2;
            }
        }
        s
    }

    fn edge(&mut self, eye: [f64; 3], a: [f64; 3], b: [f64; 3]) {
        let rel = |p: [f64; 3]| [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2]];
        let (a, b) = (rel(a), rel(b));
        if a[0].hypot(a[2]).min(b[0].hypot(b[2])) < 0.5 {
            return;
        }
        let (za, zb) = (azalt(a).0, azalt(b).0);
        let turn = (zb - za + 540.0).rem_euclid(360.0) - 180.0;
        let bin = 360.0 / BINS as f64;
        let n = (turn.abs() / bin).ceil() as usize + 1;
        // 변을 같은 각도로 나눈다. 길이로 나누면 가까운 벽의 가운데서 칸을 건너뛴다
        let cross = |p: [f64; 3], d: (f64, f64)| p[0] * d.1 + p[2] * d.0;
        for k in 0..=n {
            let d = (za + turn * k as f64 / n as f64).to_radians().sin_cos();
            let (ca, cb) = (cross(a, d), cross(b, d));
            let t = if (ca - cb).abs() < 1e-9 { k as f64 / n as f64 } else { (ca / (ca - cb)).clamp(0.0, 1.0) };
            let p: [f64; 3] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            let (az, alt) = azalt(p);
            let i = (az / 360.0 * BINS as f64) as usize % BINS;
            self.0[i] = self.0[i].max(alt as f32);
        }
    }

    pub fn at(&self, az: f64) -> f64 {
        let x = az.rem_euclid(360.0) / 360.0 * BINS as f64 - 0.5;
        let i = x.floor();
        let g = |k: f64| self.0[k.rem_euclid(BINS as f64) as usize] as f64;
        g(i) + (g(i + 1.0) - g(i)) * (x - i)
    }
}
