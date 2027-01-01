//! 이어지는 지도: 둘레 조각 만들기(작업자 스레드)와 들고 있기, 걷기, 장면 옮기기.

use crate::render::{ChunkDraw, ChunkGpu};
use crate::{err, Engine};
use engine_core::chunk::{self, Chunk};
use engine_core::geo::{lonlat_to_tile, tile_to_lonlat, point_in_rings, Frame};
use engine_core::scene::VECTOR_ZOOM;
use engine_core::terrain::DemTile;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

/// 사람 눈높이(m)
pub(crate) const EYE: f64 = 1.6;

// ---- 작업자 스레드에서 쓰는 것 ----

#[wasm_bindgen]
#[derive(Default)]
pub struct ChunkMaker {
    dem: HashMap<(u32, u32), DemTile>,
}

#[wasm_bindgen]
impl ChunkMaker {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        console_error_panic_hook::set_once();
        Self::default()
    }
    pub fn has_dem(&self, x: u32, y: u32) -> bool {
        self.dem.contains_key(&(x, y))
    }
    pub fn add_dem(&mut self, x: u32, y: u32, png: &[u8]) -> Result<(), JsError> {
        self.dem.insert((x, y), DemTile::from_png(png).map_err(err)?);
        Ok(())
    }
    pub fn make(&mut self, x: u32, y: u32, pbf: &[u8]) -> Result<ChunkData, JsError> {
        self.dem.retain(|k, _| k.0.abs_diff(x).max(k.1.abs_diff(y)) <= 4);
        Ok(ChunkData(chunk::build(x, y, pbf, &self.dem).map_err(err)?))
    }
}

#[wasm_bindgen]
pub struct ChunkData(Chunk);

#[wasm_bindgen]
impl ChunkData {
    pub fn size(&self) -> f64 {
        self.0.size
    }
    pub fn terrain_vertices(&self) -> Vec<u8> {
        self.0.terrain.vertex_bytes().to_vec()
    }
    pub fn terrain_indices(&self) -> Vec<u32> {
        self.0.terrain.indices.clone()
    }
    pub fn building_vertices(&self) -> Vec<u8> {
        self.0.buildings.vertex_bytes().to_vec()
    }
    pub fn building_indices(&self) -> Vec<u32> {
        self.0.buildings.indices.clone()
    }
    pub fn heights(&self) -> Vec<f32> {
        self.0.heights.clone()
    }
    pub fn roofs(&self) -> Vec<f32> {
        self.0.roofs.clone()
    }
    pub fn ground_index(&self) -> Vec<u32> {
        crate::ground_index(&self.0.ground)
    }
    pub fn ground_points(&self) -> Vec<f32> {
        crate::ground_points(&self.0.ground)
    }
}

// ---- 화면 쪽 ----

pub(crate) struct Held {
    frame: Frame,
    gpu: ChunkGpu,
    heights: Vec<f32>,
    roofs: Vec<f32>,
    low: f64,
    high: f64,
}

#[derive(Default)]
pub(crate) struct Chunks {
    pub map: HashMap<(u32, u32), Held>,
    pub reach: f64,
    /// 층수를 바꿔 본 건물: (경도·위도, 높이). 장면을 옮겨도 이어 간다
    pub edits: Vec<([f64; 2], f64)>,
}

impl Chunks {
    pub fn roofs(&self, scene: &Frame) -> Vec<([f64; 2], &[f32])> {
        self.map.values().map(|c| (scene.to_local(c.frame.lon0, c.frame.lat0), &c.roofs[..])).collect()
    }
    pub fn draws(&self, scene: &Frame) -> Vec<ChunkDraw<'_>> {
        let half = 1100.0f64;
        self.map
            .values()
            .filter(|c| c.gpu.ready)
            .map(|c| {
                let off = scene.to_local(c.frame.lon0, c.frame.lat0);
                let dy = (c.high - c.low) / 2.0;
                ChunkDraw { gpu: &c.gpu, off, center: [off[0], (c.high + c.low) / 2.0, off[1]], r: (half * half * 2.0 + dy * dy).sqrt() }
            })
            .collect()
    }
    /// 들고 있는 조각들의 가장 낮은 곳과 높은 곳
    pub fn range(&self, low: f64, high: f64) -> (f64, f64) {
        self.map.values().fold((low, high), |(l, h), c| (l.min(c.low), h.max(c.high)))
    }
}

impl Engine {
    /// 지도를 보고 있는 곳(장면 좌표)
    pub(crate) fn focus(&self) -> [f64; 2] {
        let (map, sky) = (self.cam.target, self.s.look.eye);
        let s = self.flight.map_or(self.s.on as u8 as f64, |f| f.0);
        [map[0] + (sky[0] - map[0]) * s, map[2] + (sky[2] - map[2]) * s]
    }
    /// 땅 높이. 읽어 둔 지도가 없는 곳이면 None
    pub(crate) fn ground_at(&self, x: f64, z: f64) -> Option<f64> {
        let s = self.scene.as_ref()?;
        if x.abs() <= s.half && z.abs() <= s.half {
            return Some(s.terrain.height(x, z));
        }
        let [lon, lat] = s.frame.to_lonlat(x, z);
        let t = lonlat_to_tile(lon, lat, VECTOR_ZOOM);
        let k = (t[0] as u32, t[1] as u32);
        chunk::height_in(k.0, k.1, &self.c.map.get(&k)?.heights, lon, lat)
    }
    pub(crate) fn rebase(&mut self, old: Frame) {
        let Some(s) = &self.scene else { return };
        let go = |p: [f64; 3]| {
            let ll = old.to_lonlat(p[0], p[2]);
            s.frame.to_local(ll[0], ll[1])
        };
        let t = go(self.cam.target);
        self.cam.target = [t[0], s.terrain.height(t[0], t[1]), t[1]];
        let e = go(self.s.look.eye);
        let y = self.s.look.eye[1];
        self.s.look.eye = [e[0], y, e[1]];
        // 고른 건물을 새 장면에서 다시 찾는다
        self.selected = self.selected.take().and_then(|mut h| {
            let p = go(h.pos);
            h.pos = [p[0], h.pos[1], p[1]];
            if p[0].abs().max(p[1].abs()) > s.radius {
                return None;
            }
            if h.building.is_some() {
                let i = self.picked.map(|c| s.frame.to_local(c[0], c[1]))?;
                h.building = Some(s.buildings.iter().position(|b| {
                    let c = b.center();
                    (c[0] - i[0]).hypot(c[1] - i[1]) < 1.0 && h.pos[1] >= b.bottom - 1.0 && h.pos[1] <= b.top + 1.0
                })?);
            }
            Some(h)
        });
    }
}

#[wasm_bindgen]
impl Engine {
    /// 보는 곳 둘레에 있어야 하는데 아직 없는 조각 [x, y, …]. 가까운 것부터. 멀어진 조각은 버린다.
    pub fn want_chunks(&mut self, base: f64) -> Result<Vec<u32>, JsError> {
        let f = self.focus();
        let s = self.scene()?;
        let near = base.max(s.half * 1.45);
        let reach = if self.s.on { near } else { self.cam.dist.clamp(near, near * 1.75) };
        let want = chunk::around(&s.frame, f[0], f[1], reach);
        let keep = chunk::around(&s.frame, f[0], f[1], reach + 1500.0);
        self.c.reach = reach;
        let gone: Vec<_> = self.c.map.keys().filter(|k| !keep.contains(k)).copied().collect();
        for k in gone {
            if let Some(c) = self.c.map.remove(&k) {
                self.r.free_chunk(c.gpu);
            }
        }
        Ok(want.into_iter().filter(|k| !self.c.map.contains_key(k)).flat_map(|k| [k.0, k.1]).collect())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn add_chunk(&mut self, x: u32, y: u32, tv: &[u8], ti: &[u32], bv: &[u8], bi: &[u32], heights: Vec<f32>, roofs: Vec<f32>) -> Result<(), JsError> {
        if let Some(c) = self.c.map.remove(&(x, y)) {
            self.r.free_chunk(c.gpu);
        }
        let frame = chunk::chunk_frame(x, y);
        let at = |i: u32, j: u32| {
            let ll = tile_to_lonlat((x + i) as f64, (y + j) as f64, VECTOR_ZOOM);
            frame.to_local(ll[0], ll[1])
        };
        let (nw, se) = (at(0, 0), at(1, 1));
        let gpu = self.r.make_chunk((tv, ti), (bv, bi), [nw[0], nw[1], se[0] - nw[0], se[1] - nw[1]]).map_err(err)?;
        let low = heights.iter().copied().fold(f32::MAX, f32::min) as f64 - 25.0;
        let mut high = heights.iter().copied().fold(0.0, f32::max) as f64;
        let mut i = 0;
        while i + 1 < roofs.len() {
            high = high.max(roofs[i] as f64);
            i += 2 + roofs[i + 1] as usize * 2;
        }
        self.c.map.insert((x, y), Held { frame, gpu, heights, roofs, low, high: high + 10.0 });
        Ok(())
    }
    /// 위성사진이 늦게 오면 그 사이에 버려진 조각일 수 있다. 그때는 false
    pub fn set_chunk_image(&mut self, x: u32, y: u32, img: &JsValue, photo: bool) -> bool {
        let Some(c) = self.c.map.get_mut(&(x, y)) else { return false };
        c.gpu.paint = self.r.fill(c.gpu.ground, img, photo);
        c.gpu.ready = true;
        true
    }
    /// 둘레 조각을 모두 버린다 (지면 그림을 바꿀 때)
    pub fn drop_chunks(&mut self) {
        for (_, c) in std::mem::take(&mut self.c.map) {
            self.r.free_chunk(c.gpu);
        }
    }
    /// 들고 있는 조각 수
    pub fn chunk_count(&self) -> usize {
        self.c.map.len()
    }

    /// [위도, 경도, 장면 가운데에서 벗어난 거리, 먼 지형 가운데에서 벗어난 거리]
    pub fn drift(&self) -> Result<Vec<f64>, JsError> {
        let (f, s) = (self.focus(), self.scene()?);
        let ll = s.frame.to_lonlat(f[0], f[1]);
        let far = self.s.far_frame().map_or(0.0, |o| {
            let p = o.to_local(ll[0], ll[1]);
            p[0].hypot(p[1])
        });
        Ok(vec![ll[1], ll[0], f[0].abs().max(f[1].abs()), far])
    }

    /// 화면 위치를 눌렀을 때 닿는 땅 [위도, 경도, x, z, 거리]. 하늘이면 빈 배열.
    /// 하늘 보기에서는 건물 벽을 누르면 그 벽에서 조금 떨어진 곳을 돌려준다.
    pub fn ground_hit(&self, u: f64, v: f64) -> Result<Vec<f64>, JsError> {
        let s = self.scene()?;
        let mut cam = self.cam;
        if self.s.on {
            cam = self.sky_camera();
        }
        let (o, d) = (cam.eye(), cam.ray(u * 2.0 - 1.0, 1.0 - v * 2.0));
        let wall = if self.s.on { s.pick(o, d).filter(|h| h.building.is_some()) } else { None };
        let far = wall.map_or(6000.0, |h| h.t);
        let mut t = 0.0;
        let mut hit = None;
        while t < far && d[1] < 0.3 {
            let t1 = t + (t * 0.01).max(1.0);
            let p: [f64; 3] = std::array::from_fn(|i| o[i] + d[i] * t1);
            let Some(g) = self.ground_at(p[0], p[2]) else { break };
            if p[1] <= g {
                hit = Some((p[0], p[2], t1));
                break;
            }
            t = t1;
        }
        if let (None, Some(h)) = (hit, wall) {
            if h.normal[1] < 0.5 {
                // 벽에 코를 대지 않게 오던 길로 조금 물러선다
                let flat = d[0].hypot(d[2]).max(1e-6);
                let back = 12.0f64.min(h.t * flat * 0.5);
                hit = Some((h.pos[0] - d[0] / flat * back, h.pos[2] - d[2] / flat * back, h.t));
            }
        }
        Ok(hit.map_or(vec![], |(x, z, t)| {
            let ll = s.frame.to_lonlat(x, z);
            vec![ll[1], ll[0], x, z, t]
        }))
    }

    /// 그 자리에서 발을 디딜 높이. 건물 벽에 막히거나 지도가 없으면 None
    fn step_height(&self, x: f64, z: f64) -> Option<f64> {
        let feet = self.s.look.eye[1] - EYE;
        let mut y = self.ground_at(x, z)?;
        for b in self.scene.iter().flat_map(|s| &s.buildings) {
            if x >= b.bbox[0] && x <= b.bbox[2] && z >= b.bbox[1] && z <= b.bbox[3] && point_in_rings([x, z], &b.rings) {
                if b.top <= feet + 0.6 {
                    y = y.max(b.top);
                } else if b.bottom < feet + 2.0 {
                    return None;
                }
            }
        }
        Some(y)
    }
    /// 바라보는 쪽으로 걷는다(m). 벽을 만나면 옆으로 비켜 간다. 움직이지 못했으면 false
    pub fn walk(&mut self, forward: f64, right: f64) -> bool {
        let (s, c) = self.s.heading().to_radians().sin_cos();
        let d = [s * forward + c * right, -c * forward + s * right];
        let n = d[0].hypot(d[1]).ceil().max(1.0);
        let mut moved = false;
        for _ in 0..n as usize {
            let e = self.s.look.eye;
            let next = [0.0f64, 35.0, -35.0, 70.0, -70.0, 88.0, -88.0].into_iter().find_map(|a| {
                let (s, c) = a.to_radians().sin_cos();
                let (x, z) = (e[0] + (d[0] * c - d[1] * s) / n, e[2] + (d[0] * s + d[1] * c) / n);
                self.step_height(x, z).map(|y| [x, y + EYE, z])
            });
            let Some(p) = next else { break };
            self.s.look.eye = p;
            moved = true;
        }
        moved
    }
    /// 눈을 그 자리 땅 위로 옮긴다. 미끄러지듯 옮길 때 쓰며, 높이는 k(0~1)만큼만 따라간다.
    pub fn glide_to(&mut self, x: f64, z: f64, k: f64) -> bool {
        let Some(g) = self.ground_at(x, z) else { return false };
        let y = self.s.look.eye[1];
        self.s.look.eye = [x, y + (g + EYE - y) * k.clamp(0.0, 1.0), z];
        true
    }
}
