//! 위경도 ↔ 로컬 미터 좌표, 웹 메르카토르 타일 좌표.

use std::f64::consts::PI;

/// 중심점 둘레의 작은 영역(수 km)을 평면으로 보는 로컬 좌표계.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub lat0: f64,
    pub lon0: f64,
    m_per_lon: f64,
    m_per_lat: f64,
}

impl Frame {
    pub fn new(lat0: f64, lon0: f64) -> Self {
        // WGS84 타원체의 위도별 1도 길이
        let (a, e2) = (6_378_137.0_f64, 0.006_694_379_990_14_f64);
        let s = lat0.to_radians().sin();
        let w = (1.0 - e2 * s * s).sqrt();
        let n = a / w;
        let m = a * (1.0 - e2) / (w * w * w);
        Frame {
            lat0,
            lon0,
            m_per_lon: n * lat0.to_radians().cos() * PI / 180.0,
            m_per_lat: m * PI / 180.0,
        }
    }

    /// (경도, 위도) → (x 동쪽, z 남쪽)
    pub fn to_local(&self, lon: f64, lat: f64) -> [f64; 2] {
        [
            (lon - self.lon0) * self.m_per_lon,
            -(lat - self.lat0) * self.m_per_lat,
        ]
    }

    /// (x, z) → (경도, 위도)
    pub fn to_lonlat(&self, x: f64, z: f64) -> [f64; 2] {
        [self.lon0 + x / self.m_per_lon, self.lat0 - z / self.m_per_lat]
    }
}

/// 경도·위도 → 실수 타일 좌표 (정수부 = 타일 번호, 소수부 = 타일 안 위치)
pub fn lonlat_to_tile(lon: f64, lat: f64, zoom: u32) -> [f64; 2] {
    let n = (1u64 << zoom) as f64;
    let r = lat.to_radians();
    [
        (lon + 180.0) / 360.0 * n,
        (1.0 - r.tan().asinh() / PI) / 2.0 * n,
    ]
}

pub fn tile_to_lonlat(x: f64, y: f64, zoom: u32) -> [f64; 2] {
    let n = (1u64 << zoom) as f64;
    [
        x / n * 360.0 - 180.0,
        (PI * (1.0 - 2.0 * y / n)).sinh().atan().to_degrees(),
    ]
}

/// 중심에서 사방 half(m)를 덮는 타일 번호 목록
pub fn tiles_covering(frame: &Frame, half: f64, zoom: u32) -> Vec<(u32, u32)> {
    let nw = frame.to_lonlat(-half, -half);
    let se = frame.to_lonlat(half, half);
    let a = lonlat_to_tile(nw[0], nw[1], zoom);
    let b = lonlat_to_tile(se[0], se[1], zoom);
    let max = (1u32 << zoom) - 1;
    let mut out = Vec::new();
    for y in (a[1].max(0.0) as u32)..=(b[1].max(0.0) as u32).min(max) {
        for x in (a[0].max(0.0) as u32)..=(b[0].max(0.0) as u32).min(max) {
            out.push((x, y));
        }
    }
    out
}

/// 부호 있는 넓이. 화면처럼 y가 아래로 향하는 좌표에서 시계 방향이면 양수.
pub fn signed_area(ring: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// 짝홀 규칙으로 점이 다각형(구멍 포함) 안인지 판정
pub fn point_in_rings(p: [f64; 2], rings: &[Vec<[f64; 2]>]) -> bool {
    let mut inside = false;
    for ring in rings {
        let mut j = ring.len().wrapping_sub(1);
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[j]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

/// 축에 나란한 사각형으로 다각형 자르기 (Sutherland–Hodgman)
pub fn clip_ring(ring: &[[f64; 2]], min: f64, max: f64) -> Vec<[f64; 2]> {
    let mut cur = ring.to_vec();
    for (axis, limit, keep_less) in [(0, min, false), (0, max, true), (1, min, false), (1, max, true)] {
        if cur.is_empty() {
            break;
        }
        let inside = |p: &[f64; 2]| if keep_less { p[axis] <= limit } else { p[axis] >= limit };
        if cur.iter().all(inside) {
            continue;
        }
        let mut next = Vec::with_capacity(cur.len() + 4);
        for i in 0..cur.len() {
            let (a, b) = (cur[i], cur[(i + 1) % cur.len()]);
            let (ia, ib) = (inside(&a), inside(&b));
            if ia {
                next.push(a);
            }
            if ia != ib {
                let t = (limit - a[axis]) / (b[axis] - a[axis]);
                let mut p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                p[axis] = limit;
                next.push(p);
            }
        }
        cur = next;
    }
    cur
}
