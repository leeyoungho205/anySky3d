//! 일조 분석.
//!
//! * `exposure`  — 한 점을 광선으로 정확히 검사 (5분 간격)
//! * `heatmap`   — 영역 전체를 높이 격자로 빠르게 훑기 (10분 간격)

use crate::geo::point_in_rings;
use crate::scene::Scene;
use crate::sun::{self, Date};
use crate::FLOOR_HEIGHT;
use serde::Serialize;

pub const STEP_MIN: i32 = 5;

/// 법원이 일조권 침해를 따질 때 흔히 쓰는 동지일 기준
/// (9~15시 중 연속 2시간 이상, 또는 8~16시 중 합계 4시간 이상)
pub const LONGEST_LIMIT: i32 = 120;
pub const TOTAL_LIMIT: i32 = 240;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Exposure {
    /// 해가 드는 구간들 [시작 분, 끝 분]
    pub spans: Vec<[i32; 2]>,
    pub total_day: i32,
    pub total_8_16: i32,
    pub longest_9_15: i32,
    pub meets: bool,
}

#[derive(Serialize)]
pub struct Floor {
    pub floor: i32,
    pub total_8_16: i32,
    pub longest_9_15: i32,
    pub meets: bool,
}

pub struct Heatmap {
    pub n: usize,
    /// 칸마다 해가 드는 분 (북서쪽부터, 동쪽으로 먼저)
    pub minutes: Vec<u16>,
    pub from: i32,
    pub to: i32,
}

/// 하루 중 해가 떠 있는 시각과 방향. 여러 점을 검사할 때 한 번만 계산한다.
pub fn sun_samples(scene: &Scene, date: Date) -> Vec<(i32, [f64; 3])> {
    (0..1440)
        .step_by(STEP_MIN as usize)
        .filter_map(|m| {
            let p = sun::position(scene.frame.lat0, scene.frame.lon0, date, m as f64 + STEP_MIN as f64 / 2.0);
            (p.elevation > 0.0).then(|| (m, p.dir()))
        })
        .collect()
}

/// 구간 목록에서 [from, to) 안의 합계와 가장 긴 연속 시간
fn within(spans: &[[i32; 2]], from: i32, to: i32) -> (i32, i32) {
    spans.iter().fold((0, 0), |(sum, max), s| {
        let len = (s[1].min(to) - s[0].max(from)).max(0);
        (sum + len, max.max(len))
    })
}

impl Scene {
    /// 점 p(법선 n인 면 위)에 해가 드는 시간
    pub fn exposure(&self, p: [f64; 3], n: [f64; 3], samples: &[(i32, [f64; 3])]) -> Exposure {
        // 면에 파묻히지 않게 살짝 띄운다. 땅과 지붕은 0.5 m 위에서 잰다.
        let lift = if n[1] > 0.5 { 0.5 } else { 0.05 };
        let o = [p[0] + n[0] * lift, p[1] + n[1] * lift, p[2] + n[2] * lift];
        let mut spans: Vec<[i32; 2]> = Vec::new();
        for &(m, d) in samples {
            let facing = n[0] * d[0] + n[1] * d[1] + n[2] * d[2] > 0.0;
            if facing && !self.occluded(o, d) {
                match spans.last_mut() {
                    Some(s) if s[1] == m => s[1] = m + STEP_MIN,
                    _ => spans.push([m, m + STEP_MIN]),
                }
            }
        }
        let total_8_16 = within(&spans, 480, 960).0;
        let longest_9_15 = within(&spans, 540, 900).1;
        Exposure {
            total_day: within(&spans, 0, 1440).0,
            total_8_16,
            longest_9_15,
            meets: longest_9_15 >= LONGEST_LIMIT || total_8_16 >= TOTAL_LIMIT,
            spans,
        }
    }

    /// 벽의 한 자리에서 1층부터 꼭대기까지 층마다 (창 가운데 높이 1.5 m)
    pub fn floors(&self, id: usize, p: [f64; 3], n: [f64; 3], samples: &[(i32, [f64; 3])]) -> Vec<Floor> {
        let b = &self.buildings[id];
        let count = (b.height() / FLOOR_HEIGHT).round().max(1.0) as i32;
        (1..=count)
            .map(|floor| (floor, b.ground + (floor - 1) as f64 * FLOOR_HEIGHT + 1.5))
            .filter(|&(_, y)| y > b.bottom && y < b.top)
            .map(|(floor, y)| {
                let e = self.exposure([p[0], y, p[2]], n, samples);
                Floor { floor, total_8_16: e.total_8_16, longest_9_15: e.longest_9_15, meets: e.meets }
            })
            .collect()
    }

    /// 건물에서 남쪽을 가장 넓게 바라보는 벽의 가운데 (평면 위치, 법선)
    pub fn south_wall(&self, id: usize) -> ([f64; 2], [f64; 3]) {
        let ring = &self.buildings[id].rings[0];
        let mut best = (f64::MIN, [0.0; 2], [0.0, 0.0, 1.0]);
        for i in 0..ring.len() {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            let e = [q[0] - p[0], q[1] - p[1]];
            // 바깥 법선의 남쪽 성분 × 길이 = −e.x
            if -e[0] > best.0 {
                let l = e[0].hypot(e[1]);
                best = (-e[0], [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0], [e[1] / l, 0.0, -e[0] / l]);
            }
        }
        (best.1, best.2)
    }

    /// 높이 격자. 건물 칸은 지붕 높이.
    fn height_grid(&self, n: usize) -> Vec<f32> {
        let c = 2.0 * self.half / n as f64;
        let pos = |i: usize| -self.half + (i as f64 + 0.5) * c;
        let mut g = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                g.push(self.terrain.height(pos(i), pos(j)) as f32);
            }
        }
        let cell = |v: f64| ((v + self.half) / c).clamp(0.0, n as f64 - 1.0) as usize;
        for b in &self.buildings {
            for j in cell(b.bbox[1])..=cell(b.bbox[3]) {
                for i in cell(b.bbox[0])..=cell(b.bbox[2]) {
                    if point_in_rings([pos(i), pos(j)], &b.rings) {
                        let h = &mut g[j * n + i];
                        *h = h.max(b.top as f32);
                    }
                }
            }
        }
        g
    }

    /// 영역 전체의 일조 시간. 땅은 지면에서, 건물 칸은 지붕에서 잰 값.
    ///
    /// 태양 방향과 나란한 선을 따라 "그림자 높이"를 물려주며 훑으므로
    /// 시각 하나에 칸마다 연산 한 번이면 된다.
    pub fn heatmap(&self, date: Date, from: i32, to: i32) -> Heatmap {
        const STEP: i32 = 10;
        let n = ((self.half * 2.0 / 2.0).ceil() as usize).min(1600);
        let cell = 2.0 * self.half / n as f64;
        let rows = self.height_grid(n); // z가 바깥 순서
        let cols = transpose(&rows, n); // x가 바깥 순서
        let mut by_row = vec![0u16; n * n];
        let mut by_col = vec![0u16; n * n];
        for m in (from..to).step_by(STEP as usize) {
            let p = sun::position(self.frame.lat0, self.frame.lon0, date, m as f64 + STEP as f64 / 2.0);
            if p.elevation <= 0.0 {
                continue;
            }
            let d = p.dir();
            let flat = d[0].hypot(d[2]);
            if flat < 1e-6 {
                continue;
            }
            let rise = d[1] / flat;
            if d[2].abs() >= d[0].abs() {
                sweep(&rows, &mut by_row, n, cell, d[2], d[0], rise, STEP as u16);
            } else {
                sweep(&cols, &mut by_col, n, cell, d[0], d[2], rise, STEP as u16);
            }
        }
        for (a, b) in by_row.iter_mut().zip(transpose(&by_col, n)) {
            *a += b;
        }
        Heatmap { n, minutes: by_row, from, to }
    }

    /// 보여 주는 영역의 땅(건물 제외) 가운데 `limit`분 이상 해가 드는 비율
    pub fn sunny_share(&self, h: &Heatmap, limit: u16) -> f64 {
        let grid = self.height_grid(h.n);
        let c = 2.0 * self.half / h.n as f64;
        let pos = |i: usize| -self.half + (i as f64 + 0.5) * c;
        let (mut all, mut ok) = (0u32, 0u32);
        for j in 0..h.n {
            for i in 0..h.n {
                let (x, z) = (pos(i), pos(j));
                if x.abs() > self.radius || z.abs() > self.radius {
                    continue;
                }
                let k = j * h.n + i;
                if grid[k] as f64 - self.terrain.height(x, z) > 0.5 {
                    continue;
                }
                all += 1;
                ok += (h.minutes[k] >= limit) as u32;
            }
        }
        if all == 0 { 0.0 } else { ok as f64 / all as f64 }
    }
}

fn transpose<T: Copy + Default>(a: &[T], n: usize) -> Vec<T> {
    let mut out = vec![T::default(); n * n];
    for j in 0..n {
        for i in 0..n {
            out[i * n + j] = a[j * n + i];
        }
    }
    out
}

/// `major`는 바깥 순서 축, `minor`는 안쪽 축의 태양 방향 성분(|major| ≥ |minor|).
#[allow(clippy::too_many_arguments)]
fn sweep(h: &[f32], out: &mut [u16], n: usize, cell: f64, major: f64, minor: f64, rise: f64, add: u16) {
    let slope = minor / major;
    let drop = (cell * (1.0 + slope * slope).sqrt() * rise) as f32;
    // 해가 있는 쪽 줄부터 반대쪽으로
    let line = |k: usize| if major > 0.0 { n - 1 - k } else { k };
    let sign = if major > 0.0 { -1.0 } else { 1.0 };
    let shift = |k: usize| (slope * sign * k as f64).round() as i64;
    let last = shift(n - 1);
    // 같은 태양 광선 위의 칸은 (안쪽 번호 − shift)가 같다
    let base = last.max(0);
    let mut shadow = vec![f32::MIN; n + last.unsigned_abs() as usize];
    for k in 0..n {
        let off = (base - shift(k)) as usize;
        let row = line(k) * n;
        let (hs, os) = (&h[row..row + n], &mut out[row..row + n]);
        for ((s, &y), o) in shadow[off..off + n].iter_mut().zip(hs).zip(os) {
            *o += if *s <= y + 0.5 { add } else { 0 };
            *s = s.max(y) - drop;
        }
    }
}
