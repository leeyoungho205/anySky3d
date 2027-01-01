//! 둘레 지도 조각: 벡터 타일 한 장 크기의 땅과 건물. 한 번 만들어 그래픽 카드에 올리고 계속 쓴다.
//! 그림자나 일조 계산에는 쓰지 않는다 (그건 가운데의 정밀한 장면이 맡는다).

use crate::geo::{lonlat_to_tile, tile_to_lonlat, tiles_covering, Frame};
use crate::mesh::{Mesh, Vertex, ID_TERRAIN};
use crate::mvt;
use crate::scene::{read_ground, read_osm_buildings, sea_rings, GroundShape, DEM_ZOOM, LAYERS, VECTOR_ZOOM};
use crate::terrain::{DemTile, Terrain};
use std::collections::HashMap;

/// 한 변의 점 개수 (약 20 m 간격)
pub const N: usize = 97;
/// 이웃 조각과 높이가 조금 달라도 틈이 보이지 않게 아래로 늘어뜨리는 길이(m)
const SKIRT: f64 = 25.0;
/// 건물 가운데의 위치를 id 하나에 담을 때 쓰는 범위(m)
pub const PACK: f64 = 1100.0;

pub struct Chunk {
    pub frame: Frame,
    /// 타일 한 변의 길이(m)
    pub size: f64,
    /// 타일 안을 N×N으로 나눈 높이 (북서쪽부터)
    pub heights: Vec<f32>,
    pub terrain: Mesh,
    pub buildings: Mesh,
    pub ground: Vec<GroundShape>,
    /// 지평선을 가릴 만한 건물의 지붕: (해발 높이, 점 수, 점 x·z…)의 반복
    pub roofs: Vec<f32>,
}

pub fn chunk_frame(x: u32, y: u32) -> Frame {
    let c = tile_to_lonlat(x as f64 + 0.5, y as f64 + 0.5, VECTOR_ZOOM);
    Frame::new(c[1], c[0])
}

/// 건물 가운데 → id. 셰이더가 정밀한 장면 안에 든 건물을 골라 숨기는 데 쓴다.
pub fn pack_center(c: [f64; 2]) -> f32 {
    let q = |v: f64| ((v / PACK + 1.0) * 2047.5).round().clamp(0.0, 4095.0);
    (q(c[0]) * 4096.0 + q(c[1])) as f32
}

/// dem에는 이웃 타일까지 있어야 이음새의 높이가 맞는다. 자기 타일이 없으면 평지로 만든다.
pub fn build(x: u32, y: u32, pbf: &[u8], dem: &HashMap<(u32, u32), DemTile>) -> Result<Chunk, String> {
    let layers = mvt::decode(pbf, LAYERS)?;
    let frame = chunk_frame(x, y);
    let at = |u: f64, v: f64| {
        let ll = tile_to_lonlat(x as f64 + u, y as f64 + v, VECTOR_ZOOM);
        frame.to_local(ll[0], ll[1])
    };
    let (nw, se) = (at(0.0, 0.0), at(1.0, 1.0));
    let half = nw.iter().chain(&se).fold(0.0f64, |m, v| m.max(v.abs()));
    let mut land = Terrain::from_dem(&frame, half, DEM_ZOOM, dem).unwrap_or_else(|| Terrain::flat(half));
    for r in sea_rings(&frame, x, y, &layers) {
        land.flatten(&r);
    }
    let (mut buildings, mut roofs) = (Mesh::default(), vec![]);
    for b in read_osm_buildings(&frame, x, y, &layers, &land, f64::MAX, f64::MAX) {
        buildings.add_building(pack_center(b.center()), b.seed(&frame), &b);
        if b.height() >= 10.0 {
            roofs.extend([b.top as f32, b.rings[0].len() as f32]);
            roofs.extend(b.rings[0].iter().flatten().map(|v| *v as f32));
        }
    }

    let step = |i: usize| i as f64 / (N - 1) as f64;
    let mut heights = Vec::with_capacity(N * N);
    let mut terrain = Mesh::default();
    for j in 0..N {
        for i in 0..N {
            let p = at(step(i), step(j));
            let h = land.height(p[0], p[1]);
            heights.push(h as f32);
            terrain.vertices.push(Vertex::new([p[0], h, p[1]], land.normal(p[0], p[1]), [step(i) as f32, step(j) as f32], ID_TERRAIN, 0));
        }
    }
    for j in 0..N - 1 {
        for i in 0..N - 1 {
            let a = (j * N + i) as u32;
            let (b, c, d) = (a + 1, a + N as u32, a + N as u32 + 1);
            terrain.indices.extend([a, c, b, b, c, d]);
        }
    }
    let e = N - 1;
    let sides: [Box<dyn Fn(usize) -> usize>; 4] =
        [Box::new(|k| k), Box::new(move |k| k * N + e), Box::new(move |k| e * N + e - k), Box::new(move |k| (e - k) * N)];
    for side in sides {
        let base = terrain.vertices.len() as u32;
        for k in 0..N {
            let top = terrain.vertices[side(k)];
            let mut low = top;
            low.pos[1] -= SKIRT as f32;
            terrain.vertices.extend([low, top]);
        }
        for k in 0..e as u32 {
            let (a, at, b, bt) = (base + k * 2, base + k * 2 + 1, base + k * 2 + 2, base + k * 2 + 3);
            terrain.indices.extend([a, bt, b, a, at, bt]);
        }
    }
    let mut ground = read_ground(&layers, |p, extent| [(p[0] / extent) as f32, (p[1] / extent) as f32]);
    ground.sort_by_key(|g| g.code);
    Ok(Chunk { frame, size: se[0] - nw[0], heights, terrain, buildings, ground, roofs })
}

/// 보는 곳에서 사방 reach(m)에 걸치는 조각. 가까운 것부터.
pub fn around(frame: &Frame, x: f64, z: f64, reach: f64) -> Vec<(u32, u32)> {
    let [lon, lat] = frame.to_lonlat(x, z);
    let t = lonlat_to_tile(lon, lat, VECTOR_ZOOM);
    let mut v = tiles_covering(&Frame::new(lat, lon), reach, VECTOR_ZOOM);
    let d = |c: &(u32, u32)| (c.0 as f64 + 0.5 - t[0]).hypot(c.1 as f64 + 0.5 - t[1]);
    v.sort_by(|a, b| d(a).total_cmp(&d(b)));
    v
}

/// 조각 안 위치(경위도)의 높이. 조각 밖이면 None.
pub fn height_in(x: u32, y: u32, heights: &[f32], lon: f64, lat: f64) -> Option<f64> {
    let t = lonlat_to_tile(lon, lat, VECTOR_ZOOM);
    let (u, v) = ((t[0] - x as f64) * (N - 1) as f64, (t[1] - y as f64) * (N - 1) as f64);
    let lim = (N - 1) as f64;
    if !(0.0..=lim).contains(&u) || !(0.0..=lim).contains(&v) {
        return None;
    }
    let (i, j) = ((u as usize).min(N - 2), (v as usize).min(N - 2));
    let (a, b) = (u - i as f64, v - j as f64);
    let g = |i: usize, j: usize| heights[j * N + i] as f64;
    Some((g(i, j) * (1.0 - a) + g(i + 1, j) * a) * (1.0 - b) + (g(i, j + 1) * (1.0 - a) + g(i + 1, j + 1) * a) * b)
}
