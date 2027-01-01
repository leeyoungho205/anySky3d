//! 그래픽 카드에 바로 올릴 수 있는 메시.

use crate::scene::Building;

/// 건물 번호는 0부터. 음수는 땅.
pub const ID_TERRAIN: f32 = -1.0;
pub const ID_SKIRT: f32 = -2.0;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub pos: [f32; 3],
    /// xyz 법선(±127), w = 127이면 영역 바깥 여유 구역의 건물
    pub nrm: [i8; 4],
    /// 벽: (벽을 따라간 거리 m, 땅에서 높이 m) · 지붕: (-1, 높이) · 땅: 지면 그림 좌표
    pub uv: [f32; 2],
    pub id: f32,
}

impl Vertex {
    pub fn new(p: [f64; 3], n: [f64; 3], uv: [f32; 2], id: f32, margin: bool) -> Self {
        let q = |v: f64| (v * 127.0).round() as i8;
        Vertex {
            pos: [p[0] as f32, p[1] as f32, p[2] as f32],
            nrm: [q(n[0]), q(n[1]), q(n[2]), if margin { 127 } else { 0 }],
            uv,
            id,
        }
    }
}

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn vertex_bytes(&self) -> &[u8] {
        // SAFETY: Vertex는 repr(C)이고 4+4+4+4+8+4 = 28바이트로 빈틈이 없다.
        unsafe {
            std::slice::from_raw_parts(self.vertices.as_ptr().cast(), std::mem::size_of_val(&self.vertices[..]))
        }
    }

    pub fn add_building(&mut self, idx: usize, b: &Building) {
        let id = idx as f32;
        let margin = !b.inner;
        for ring in &b.rings {
            let mut along = 0.0;
            for i in 0..ring.len() {
                let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                let d = [q[0] - p[0], q[1] - p[1]];
                let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
                if len < 1e-3 {
                    continue;
                }
                let n = [d[1] / len, 0.0, -d[0] / len];
                let base = self.vertices.len() as u32;
                for (c, s) in [(p, along), (q, along + len)] {
                    for y in [b.bottom, b.top] {
                        let uv = [s as f32, (y - b.ground) as f32];
                        self.vertices.push(Vertex::new([c[0], y, c[1]], n, uv, id, margin));
                    }
                }
                let (a, at, c, ct) = (base, base + 1, base + 2, base + 3);
                self.indices.extend([a, ct, c, a, at, ct]);
                along += len;
            }
        }
        let base = self.vertices.len() as u32;
        let flat: Vec<[f64; 2]> = b.rings.iter().flatten().copied().collect();
        for p in &flat {
            let uv = [-1.0, (b.top - b.ground) as f32];
            self.vertices.push(Vertex::new([p[0], b.top, p[1]], [0.0, 1.0, 0.0], uv, id, margin));
        }
        for t in b.roof.chunks_exact(3) {
            let (p, q, r) = (flat[t[0] as usize], flat[t[1] as usize], flat[t[2] as usize]);
            let up = (q[0] - p[0]) * (r[1] - p[1]) - (r[0] - p[0]) * (q[1] - p[1]) < 0.0;
            let t = if up { [t[0], t[1], t[2]] } else { [t[0], t[2], t[1]] };
            self.indices.extend(t.map(|i| base + i));
        }
    }
}
