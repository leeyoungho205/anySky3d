//! 광선 검사: 화면에서 누른 곳 찾기, 한 점에 해가 드는지 정확히 판정하기.

use crate::geo::point_in_rings;
use crate::scene::{Building, Scene};

const CELL: f64 = 25.0;

/// 건물을 평면 격자에 나눠 담아 광선이 지나는 칸의 건물만 검사한다.
pub struct GridIndex {
    half: f64,
    n: usize,
    cells: Vec<Vec<u32>>,
}

impl GridIndex {
    pub fn new(half: f64, buildings: &[Building]) -> Self {
        // 가장자리에 걸친 건물도 담도록 한 칸씩 넉넉히
        let half = half + CELL * 4.0;
        let n = (half * 2.0 / CELL).ceil() as usize;
        let mut cells = vec![Vec::new(); n * n];
        let at = |v: f64| (((v + half) / CELL).max(0.0) as usize).min(n - 1);
        for (id, b) in buildings.iter().enumerate() {
            for j in at(b.bbox[1])..=at(b.bbox[3]) {
                for i in at(b.bbox[0])..=at(b.bbox[2]) {
                    cells[j * n + i].push(id as u32);
                }
            }
        }
        GridIndex { half, n, cells }
    }

    /// 광선(평면 투영)이 지나는 칸을 가까운 순서로 방문한다. `visit`이 true를 돌려주면 멈춘다.
    /// `visit`에는 (칸의 건물들, 이 칸을 벗어나는 거리)를 준다.
    fn walk(&self, o: [f64; 2], d: [f64; 2], mut visit: impl FnMut(&[u32], f64) -> bool) {
        let mut enter = 0.0f64;
        let mut exit = f64::MAX;
        for a in 0..2 {
            if d[a].abs() < 1e-12 {
                if o[a].abs() > self.half {
                    return;
                }
                continue;
            }
            let (t0, t1) = ((-self.half - o[a]) / d[a], (self.half - o[a]) / d[a]);
            enter = enter.max(t0.min(t1));
            exit = exit.min(t0.max(t1));
        }
        if enter > exit {
            return;
        }
        let mut c = [0i64; 2];
        let mut step = [0i64; 2];
        let mut next = [f64::MAX; 2];
        let mut delta = [f64::MAX; 2];
        for a in 0..2 {
            let g = (o[a] + d[a] * enter + self.half) / CELL;
            c[a] = (g.floor() as i64).clamp(0, self.n as i64 - 1);
            if d[a].abs() < 1e-12 {
                continue;
            }
            step[a] = if d[a] > 0.0 { 1 } else { -1 };
            delta[a] = CELL / d[a].abs();
            let edge = (c[a] + (d[a] > 0.0) as i64) as f64 * CELL - self.half;
            next[a] = (edge - o[a]) / d[a];
        }
        loop {
            let leave = next[0].min(next[1]);
            if visit(&self.cells[c[1] as usize * self.n + c[0] as usize], leave) || leave > exit {
                return;
            }
            let a = (next[1] < next[0]) as usize;
            c[a] += step[a];
            if step[a] == 0 || c[a] < 0 || c[a] >= self.n as i64 {
                return;
            }
            next[a] += delta[a];
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f64,
    pub pos: [f64; 3],
    pub normal: [f64; 3],
    /// None이면 땅
    pub building: Option<usize>,
}

/// 광선이 고리의 각 변과 만나는 거리와 그 변의 바깥쪽 법선
fn edge_hits(b: &Building, o: [f64; 2], d: [f64; 2], mut f: impl FnMut(f64, [f64; 2]) -> bool) -> bool {
    for ring in &b.rings {
        for i in 0..ring.len() {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            let e = [q[0] - p[0], q[1] - p[1]];
            let den = d[0] * e[1] - d[1] * e[0];
            if den.abs() < 1e-12 {
                continue;
            }
            let w = [p[0] - o[0], p[1] - o[1]];
            let t = (w[0] * e[1] - w[1] * e[0]) / den;
            let s = (w[0] * d[1] - w[1] * d[0]) / den;
            if (0.0..=1.0).contains(&s) && f(t, [e[1], -e[0]]) {
                return true;
            }
        }
    }
    false
}

fn at(o: [f64; 3], d: [f64; 3], t: f64) -> [f64; 3] {
    [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t]
}

impl Scene {
    /// 점 o에서 위쪽을 향하는 방향 d(단위 벡터)로 볼 때 건물이나 지형이 가리는가
    pub fn occluded(&self, o: [f64; 3], d: [f64; 3]) -> bool {
        let top = self.top();
        let dy = d[1].max(1e-6);
        let (o2, d2) = ([o[0], o[2]], [d[0], d[2]]);
        let mut blocked = false;
        self.index.walk(o2, d2, |ids, leave| {
            blocked = ids.iter().any(|&id| {
                let b = &self.buildings[id as usize];
                let t0 = ((b.bottom - o[1]) / dy).max(0.0);
                let t1 = (b.top - o[1]) / dy;
                t1 > t0
                    && (point_in_rings([o[0] + d[0] * t0, o[2] + d[2] * t0], &b.rings)
                        || edge_hits(b, o2, d2, |t, _| t > t0 && t < t1))
            });
            blocked || o[1] + dy * leave > top
        });
        if blocked || !self.has_terrain {
            return blocked;
        }
        let mut t = 5.0;
        loop {
            let p = at(o, d, t);
            if p[1] > self.terrain.max || p[0].abs() > self.half || p[2].abs() > self.half {
                return false;
            }
            if self.terrain.height(p[0], p[2]) > p[1] {
                return true;
            }
            t += self.terrain.step;
        }
    }

    /// 광선이 처음 닿는 면
    pub fn pick(&self, o: [f64; 3], d: [f64; 3]) -> Option<Hit> {
        let (o2, d2) = ([o[0], o[2]], [d[0], d[2]]);
        let mut best: Option<Hit> = None;
        let closer = |best: &Option<Hit>, t: f64| best.as_ref().is_none_or(|b| t < b.t);
        self.index.walk(o2, d2, |ids, leave| {
            for &id in ids {
                let b = &self.buildings[id as usize];
                edge_hits(b, o2, d2, |t, n| {
                    let y = o[1] + d[1] * t;
                    if t > 0.0 && y >= b.bottom && y <= b.top && closer(&best, t) {
                        let l = n[0].hypot(n[1]);
                        best = Some(Hit { t, pos: at(o, d, t), normal: [n[0] / l, 0.0, n[1] / l], building: Some(id as usize) });
                    }
                    false
                });
                if d[1] < 0.0 {
                    let t = (b.top - o[1]) / d[1];
                    let p = at(o, d, t);
                    if t > 0.0 && closer(&best, t) && point_in_rings([p[0], p[2]], &b.rings) {
                        best = Some(Hit { t, pos: p, normal: [0.0, 1.0, 0.0], building: Some(id as usize) });
                    }
                }
            }
            best.as_ref().is_some_and(|b| b.t <= leave)
        });
        if d[1] < 0.0 {
            let over = |t: f64| {
                let p = at(o, d, t);
                p[1] - self.terrain.height(p[0], p[2])
            };
            let mut t0 = ((self.terrain.max + 1.0 - o[1]) / d[1]).max(0.0);
            let end = (self.terrain.min - 1.0 - o[1]) / d[1];
            while t0 < end {
                let mut t1 = t0 + 5.0;
                if over(t1) <= 0.0 {
                    for _ in 0..30 {
                        let m = (t0 + t1) / 2.0;
                        if over(m) > 0.0 { t0 = m } else { t1 = m }
                    }
                    let p = at(o, d, t1);
                    if p[0].abs() <= self.half && p[2].abs() <= self.half && closer(&best, t1) {
                        best = Some(Hit { t: t1, pos: p, normal: self.terrain.normal(p[0], p[2]), building: None });
                    }
                    break;
                }
                t0 = t1;
            }
        }
        best
    }
}
