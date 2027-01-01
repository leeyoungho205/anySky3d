//! 지형: Terrarium PNG 해독, 격자 높이, 지형 메시.

use crate::geo::{lonlat_to_tile, point_in_rings, Frame};
use crate::mesh::{Mesh, Vertex, ID_SKIRT, ID_TERRAIN};
use std::collections::HashMap;
use std::rc::Rc;

const SIZE: usize = 256;
/// 부드럽게 만드는 횟수
const SMOOTH: usize = 6;

/// 여러 장면과 지도 조각이 같은 타일을 나눠 쓴다
#[derive(Clone)]
pub struct DemTile(Rc<Vec<f32>>);

impl DemTile {
    /// 높이(m) = R×256 + G + B/256 − 32768
    pub fn from_png(bytes: &[u8]) -> Result<Self, String> {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = dec.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0; reader.output_buffer_size().ok_or("지형 그림이 너무 큽니다")?];
        let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let ch = info.color_type.samples();
        if info.width as usize != SIZE || info.height as usize != SIZE || ch < 3 {
            return Err("지형 타일 형식이 예상과 다릅니다".into());
        }
        let h = buf[..info.buffer_size()]
            .chunks_exact(ch)
            .map(|p| p[0] as f32 * 256.0 + p[1] as f32 + p[2] as f32 / 256.0 - 32768.0)
            .collect();
        Ok(DemTile(Rc::new(h)))
    }

    /// 타일 안 위치(0~1)의 높이. 네 점을 이어 어림한다.
    pub fn sample(&self, u: f64, v: f64) -> f32 {
        let lim = (SIZE - 1) as f64;
        let (x, y) = ((u * SIZE as f64 - 0.5).clamp(0.0, lim), (v * SIZE as f64 - 0.5).clamp(0.0, lim));
        let (i, j) = ((x as usize).min(SIZE - 2), (y as usize).min(SIZE - 2));
        let (a, b) = ((x - i as f64) as f32, (y - j as f64) as f32);
        let g = |i: usize, j: usize| self.0[j * SIZE + i];
        (g(i, j) * (1.0 - a) + g(i + 1, j) * a) * (1.0 - b) + (g(i, j + 1) * (1.0 - a) + g(i + 1, j + 1) * a) * b
    }
}

pub struct Terrain {
    /// 한 변의 점 개수
    pub n: usize,
    pub half: f64,
    pub step: f64,
    pub h: Vec<f32>,
    pub min: f64,
    pub max: f64,
}

impl Terrain {
    pub fn flat(half: f64) -> Self {
        Terrain { n: 2, half, step: half * 2.0, h: vec![0.0; 4], min: 0.0, max: 0.0 }
    }

    /// 타일이 하나라도 빠지면 None (부르는 쪽에서 평지로 대신한다)
    pub fn from_dem(frame: &Frame, half: f64, zoom: u32, tiles: &HashMap<(u32, u32), DemTile>) -> Option<Self> {
        let n = (half * 2.0 / 10.0).round() as usize + 1;
        let step = half * 2.0 / (n - 1) as f64;
        let pixel = |px: i64, py: i64| -> Option<f32> {
            let (tx, ty) = (px.div_euclid(SIZE as i64), py.div_euclid(SIZE as i64));
            let t = tiles.get(&(tx as u32, ty as u32))?;
            Some(t.0[py.rem_euclid(SIZE as i64) as usize * SIZE + px.rem_euclid(SIZE as i64) as usize])
        };
        let r = (70.0 / step).round() as usize;
        // 거르기가 미치는 만큼 바깥까지 읽어야 이웃 조각과 높이가 이어진다
        let pad = 2 * r + SMOOTH;
        let m = n + 2 * pad;
        let mut raw = Vec::with_capacity(m * m);
        for j in 0..m {
            for i in 0..m {
                let [lon, lat] = frame.to_lonlat(-half + (i as f64 - pad as f64) * step, -half + (j as f64 - pad as f64) * step);
                let t = lonlat_to_tile(lon, lat, zoom);
                let (fx, fy) = (t[0] * SIZE as f64 - 0.5, t[1] * SIZE as f64 - 0.5);
                let (ix, iy) = (fx.floor(), fy.floor());
                let (u, v) = ((fx - ix) as f32, (fy - iy) as f32);
                let (ix, iy) = (ix as i64, iy as i64);
                raw.push(pixel((t[0] * SIZE as f64) as i64, (t[1] * SIZE as f64) as i64).map(|near| {
                    // 가장자리 반 픽셀은 이웃 타일이 없을 수 있어 자기 자신으로 대신한다
                    let g = |dx, dy| pixel(ix + dx, iy + dy).unwrap_or(near);
                    let a = g(0, 0) * (1.0 - u) + g(1, 0) * u;
                    let b = g(0, 1) * (1.0 - u) + g(1, 1) * u;
                    // 바다 밑바닥 깊이가 들어 있으므로 해수면에서 자른다
                    (a * (1.0 - v) + b * v).max(0.0)
                }));
            }
        }
        // 바깥쪽에 타일이 없으면 안쪽 가장자리 값을 늘여 쓴다. 안쪽이 비면 만들 수 없다.
        // 조각의 변은 타일 경계와 겹쳐서, 반올림으로 이웃에 걸친 한 줄은 안쪽 값으로 본다
        let inner = |i: usize| i.clamp(pad + 1, pad + n - 2);
        let mut h = Vec::with_capacity(m * m);
        for j in 0..m {
            for i in 0..m {
                h.push(match raw[j * m + i] {
                    Some(v) => v,
                    None => raw[inner(j) * m + inner(i)]?,
                });
            }
        }
        h = remove_buildings(&h, m, r);
        // 원자료(약 30 m 간격)의 계단을 부드럽게
        for _ in 0..SMOOTH {
            h = blur(&h, m);
        }
        let h: Vec<f32> = (0..n).flat_map(|j| h[(j + pad) * m + pad..(j + pad) * m + pad + n].to_vec()).collect();
        let min = h.iter().copied().fold(f32::MAX, f32::min) as f64;
        let max = h.iter().copied().fold(f32::MIN, f32::max) as f64;
        Some(Terrain { n, half, step, h, min, max })
    }

    /// 다각형 안쪽을 0 m로 낮춘다
    pub fn flatten(&mut self, rings: &[Vec<[f64; 2]>]) {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in rings.iter().flatten() {
            for a in 0..2 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        for j in 0..self.n {
            let z = -self.half + j as f64 * self.step;
            if z < lo[1] || z > hi[1] {
                continue;
            }
            for i in 0..self.n {
                let x = -self.half + i as f64 * self.step;
                if x >= lo[0] && x <= hi[0] && point_in_rings([x, z], rings) {
                    self.h[j * self.n + i] = 0.0;
                    self.min = self.min.min(0.0);
                }
            }
        }
    }

    /// 삼각형 메시와 같은 면 위의 높이 (영역 밖은 가장자리 값)
    pub fn height(&self, x: f64, z: f64) -> f64 {
        let lim = (self.n - 1) as f64;
        let fx = ((x + self.half) / self.step).clamp(0.0, lim);
        let fz = ((z + self.half) / self.step).clamp(0.0, lim);
        let i = (fx as usize).min(self.n - 2);
        let j = (fz as usize).min(self.n - 2);
        let (u, v) = (fx - i as f64, fz - j as f64);
        let at = |i: usize, j: usize| self.h[j * self.n + i] as f64;
        let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
        if u + v <= 1.0 {
            a + (b - a) * u + (c - a) * v
        } else {
            d + (c - d) * (1.0 - u) + (b - d) * (1.0 - v)
        }
    }

    pub fn normal(&self, x: f64, z: f64) -> [f64; 3] {
        let e = self.step.min(10.0);
        let dx = self.height(x + e, z) - self.height(x - e, z);
        let dz = self.height(x, z + e) - self.height(x, z - e);
        let v = [-dx, 2.0 * e, -dz];
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    }

    /// 땅 윗면 + 모형처럼 보이게 하는 옆면
    pub fn mesh(&self) -> Mesh {
        let n = self.n;
        let mut m = Mesh::default();
        let pos = |i: usize| -self.half + i as f64 * self.step;
        for j in 0..n {
            for i in 0..n {
                let (x, z) = (pos(i), pos(j));
                m.vertices.push(Vertex::new(
                    [x, self.h[j * n + i] as f64, z],
                    self.normal(x, z),
                    [i as f32 / (n - 1) as f32, j as f32 / (n - 1) as f32],
                    ID_TERRAIN,
                    0,
                ));
            }
        }
        for j in 0..n - 1 {
            for i in 0..n - 1 {
                let a = (j * n + i) as u32;
                let (b, c, d) = (a + 1, a + n as u32, a + n as u32 + 1);
                m.indices.extend([a, c, b, b, c, d]);
            }
        }
        let floor = self.min - (self.half * 0.03).max(12.0);
        let e = n - 1;
        // 각 변을 위에서 볼 때 시계 방향으로 돈다 (바깥쪽 법선)
        let sides: [([f64; 3], Box<dyn Fn(usize) -> (usize, usize)>); 4] = [
            ([0.0, 0.0, -1.0], Box::new(|k| (k, 0))),
            ([1.0, 0.0, 0.0], Box::new(move |k| (e, k))),
            ([0.0, 0.0, 1.0], Box::new(move |k| (e - k, e))),
            ([-1.0, 0.0, 0.0], Box::new(move |k| (0, e - k))),
        ];
        for (nrm, at) in sides {
            let base = m.vertices.len() as u32;
            for k in 0..n {
                let (i, j) = at(k);
                let (x, z) = (pos(i), pos(j));
                for y in [floor, self.h[j * n + i] as f64] {
                    m.vertices.push(Vertex::new([x, y, z], nrm, [0.0, 0.0], ID_SKIRT, 0));
                }
            }
            for k in 0..e as u32 {
                let (a, at, b, bt) = (base + k * 2, base + k * 2 + 1, base + k * 2 + 2, base + k * 2 + 3);
                m.indices.extend([a, bt, b, a, at, bt]);
            }
        }
        m
    }
}

/// 위성 고도 자료에 섞인 건물 높이를 걷어낸다 (형태학적 열림: 최솟값 → 최댓값 필터).
/// 폭이 2×r칸보다 좁은 돌출은 사라지고, 언덕처럼 넓은 지형은 남는다.
/// 가장자리 r칸은 바깥 자료가 없어 비탈이 조금 낮아질 수 있다.
pub fn remove_buildings(h: &[f32], n: usize, r: usize) -> Vec<f32> {
    let pass = |src: &[f32], stride: usize, other: usize, f: fn(f32, f32) -> f32| {
        let mut out = src.to_vec();
        for o in 0..n {
            for i in 0..n {
                out[o * other + i * stride] = (i.saturating_sub(r)..=(i + r).min(n - 1))
                    .map(|k| src[o * other + k * stride])
                    .reduce(f)
                    .unwrap();
            }
        }
        out
    };
    let low = pass(&pass(h, 1, n, f32::min), n, 1, f32::min);
    pass(&pass(&low, 1, n, f32::max), n, 1, f32::max)
}

fn blur(h: &[f32], n: usize) -> Vec<f32> {
    let pass = |src: &[f32], stride: usize, other: usize| {
        let mut out = src.to_vec();
        for o in 0..n {
            for i in 0..n {
                let at = |k: usize| src[o * other + k * stride];
                out[o * other + i * stride] =
                    (at(i.saturating_sub(1)) + 2.0 * at(i) + at((i + 1).min(n - 1))) / 4.0;
            }
        }
        out
    };
    pass(&pass(h, 1, n), n, 1)
}
