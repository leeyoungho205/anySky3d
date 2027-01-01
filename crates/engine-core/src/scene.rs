//! 타일 → 3D 장면.

use crate::geo::*;
use crate::mesh::Mesh;
use crate::mvt::{self, GeomType, Layer};
use crate::raycast::GridIndex;
use crate::terrain::{DemTile, Terrain};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub const VECTOR_ZOOM: u32 = 14;
pub const DEM_ZOOM: u32 = 14;
/// 보여 줄 영역 밖으로 더 읽는 폭(m). 바깥 건물이 안쪽에 드리우는 그림자를 놓치지 않기 위한 것.
pub const MARGIN: f64 = 300.0;
/// OpenMapTiles가 높이 정보가 없는 건물에 넣는 기본값(m)
const DEFAULT_HEIGHT: f64 = 5.0;

pub(crate) const LAYERS: &[&str] = &[
    "building", "landcover", "landuse", "park", "water", "waterway", "transportation", "poi", "place",
];

#[derive(Clone, Debug)]
pub struct Building {
    /// 바깥 고리가 먼저, 구멍이 뒤. 위에서 볼 때 바깥은 시계 방향, 구멍은 반대.
    pub rings: Vec<Vec<[f64; 2]>>,
    pub roof: Vec<u32>,
    /// 땅 높이, 벽 아래쪽, 지붕 (모두 해발 m)
    pub ground: f64,
    pub bottom: f64,
    pub top: f64,
    /// 원자료의 높이 (층수를 바꿔 본 뒤 되돌릴 때 쓴다)
    pub original_height: f64,
    pub height_known: bool,
    pub inner: bool,
    pub area: f64,
    pub bbox: [f64; 4],
    /// 건축물대장에 적힌 이름과 용도. V-World를 연결했을 때만 있다
    pub info: Option<Ledger>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Ledger {
    pub name: String,
    pub dong: String,
    /// 용도 이름 또는 다섯 자리 용도 코드
    pub usage: String,
}

/// 지도 자료에 적힌 가게·시설·번지 하나
#[derive(Clone, Debug, Serialize)]
pub struct Spot {
    pub name: String,
    /// OpenMapTiles의 분류. 번지는 "number"
    pub class: String,
    pub sub: String,
    #[serde(skip)]
    pub at: [f64; 2],
}

impl Building {
    pub fn height(&self) -> f64 {
        self.top - self.ground
    }
    pub fn center(&self) -> [f64; 2] {
        [(self.bbox[0] + self.bbox[2]) / 2.0, (self.bbox[1] + self.bbox[3]) / 2.0]
    }
    /// 확실히 건물 안쪽인 점: 가장 넓은 지붕 삼각형의 한가운데
    pub fn inside(&self) -> [f64; 2] {
        let flat: Vec<[f64; 2]> = self.rings.iter().flatten().copied().collect();
        let tri = |t: &[u32]| [flat[t[0] as usize], flat[t[1] as usize], flat[t[2] as usize]];
        let best = self.roof.chunks_exact(3).map(tri).max_by(|a, b| signed_area(a).abs().total_cmp(&signed_area(b).abs()));
        best.map_or(self.center(), |t| [(t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0])
    }
    /// 땅 위 위치로 정해지는 번호(0~127). 장면을 다시 만들어도 같은 건물은 같은 색이 된다.
    pub fn seed(&self, frame: &Frame) -> i8 {
        let c = self.center();
        let ll = frame.to_lonlat(c[0], c[1]);
        let q = |v: f64| (v * 2e4).round() as i64 as u64;
        (q(ll[0]).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(q(ll[1]).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)) >> 57) as i8
    }
}

/// 지면 그림에 그릴 도형. 좌표는 전체 영역을 0~1로 본 값.
pub struct GroundShape {
    pub code: u32,
    pub parts: Vec<Vec<[f32; 2]>>,
}

#[derive(Clone, Serialize)]
pub struct Label {
    pub name: String,
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[derive(Serialize)]
pub struct Stats {
    pub buildings: usize,
    pub height_known: usize,
    pub tallest: f64,
    pub terrain: bool,
    pub elev_min: f64,
    pub elev_max: f64,
}

pub struct Scene {
    pub frame: Frame,
    pub radius: f64,
    /// 여유 구역까지 포함한 반폭
    pub half: f64,
    pub terrain: Terrain,
    pub has_terrain: bool,
    pub buildings: Vec<Building>,
    pub index: GridIndex,
    pub ground: Vec<GroundShape>,
    pub labels: Vec<Label>,
    pub spots: Vec<Spot>,
    /// 가장 높은 지점(해발 m). 광선이 이보다 높아지면 더 볼 필요가 없다.
    top: f64,
}

pub struct SceneBuilder {
    frame: Frame,
    radius: f64,
    vector: Vec<(u32, u32, Vec<Layer>)>,
    dem: HashMap<(u32, u32), DemTile>,
    /// (경위도 고리들, 높이). 있으면 타일의 건물 대신 쓴다
    official: Vec<(Vec<Vec<[f64; 2]>>, f64, Ledger)>,
}

impl SceneBuilder {
    pub fn new(lat: f64, lon: f64, radius: f64) -> Self {
        SceneBuilder { frame: Frame::new(lat, lon), radius, vector: vec![], dem: HashMap::new(), official: vec![] }
    }
    fn half(&self) -> f64 {
        self.radius + MARGIN
    }
    pub fn vector_tiles(&self) -> Vec<(u32, u32)> {
        tiles_covering(&self.frame, self.half(), VECTOR_ZOOM)
    }
    pub fn dem_tiles(&self) -> Vec<(u32, u32)> {
        tiles_covering(&self.frame, self.half(), DEM_ZOOM)
    }
    pub fn add_vector(&mut self, x: u32, y: u32, bytes: &[u8]) -> Result<(), String> {
        self.vector.push((x, y, mvt::decode(bytes, &[LAYERS, &["housenumber"]].concat())?));
        Ok(())
    }
    pub fn add_dem(&mut self, x: u32, y: u32, png: &[u8]) -> Result<(), String> {
        self.dem.insert((x, y), DemTile::from_png(png)?);
        Ok(())
    }

    /// V-World GIS건물통합정보(GeoJSON 도형 목록)를 넣는다. 높이가 없으면 지상 층수로 어림한다.
    pub fn add_official(&mut self, features: &str) -> Result<usize, String> {
        #[derive(serde::Deserialize)]
        struct Feature {
            geometry: Option<serde_json::Value>,
            #[serde(default)]
            properties: serde_json::Map<String, serde_json::Value>,
        }
        let list: Vec<Feature> = serde_json::from_str(features).map_err(|e| e.to_string())?;
        // 숫자가 글자로 오기도 한다
        let num = |p: &serde_json::Map<String, serde_json::Value>, k: &str| {
            p.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())).filter(|v| *v > 0.0)
        };
        for f in list {
            let Some(g) = f.geometry else { continue };
            type Poly = Vec<Vec<Vec<f64>>>;
            let polys: Vec<Poly> = match g["type"].as_str() {
                Some("Polygon") => vec![serde_json::from_value(g["coordinates"].clone()).map_err(|e| e.to_string())?],
                Some("MultiPolygon") => serde_json::from_value(g["coordinates"].clone()).map_err(|e| e.to_string())?,
                _ => continue,
            };
            let p = &f.properties;
            let h = num(p, "height").or_else(|| num(p, "grnd_flr").map(|n| n * crate::FLOOR_HEIGHT)).unwrap_or(DEFAULT_HEIGHT);
            let text = |k: &str| match p.get(k) {
                Some(serde_json::Value::String(s)) => s.trim().to_string(),
                Some(serde_json::Value::Number(n)) => n.to_string(),
                _ => String::new(),
            };
            let info = Ledger { name: text("bld_nm"), dong: text("dong_nm"), usage: text("usability") };
            for poly in polys {
                let rings: Vec<Vec<[f64; 2]>> = poly.iter().map(|r| r.iter().filter(|p| p.len() > 1).map(|p| [p[0], p[1]]).collect()).collect();
                if rings.first().is_some_and(|r| r.len() > 2) {
                    self.official.push((rings, h, info.clone()));
                }
            }
        }
        Ok(self.official.len())
    }

    pub fn build(self) -> Scene {
        let half = self.half();
        let dem = Terrain::from_dem(&self.frame, half, DEM_ZOOM, &self.dem);
        let has_terrain = dem.is_some();
        let mut terrain = dem.unwrap_or_else(|| Terrain::flat(half));
        for (tx, ty, layers) in &self.vector {
            for rings in sea_rings(&self.frame, *tx, *ty, layers) {
                terrain.flatten(&rings);
            }
        }
        let terrain = terrain;

        let mut buildings = Vec::new();
        let mut ground = Vec::new();
        let mut spots = Vec::new();
        let mut labels: Vec<(i32, Label)> = Vec::new();
        for (rings, h, info) in &self.official {
            let rings = rings.iter().map(|r| r.iter().map(|p| self.frame.to_local(p[0], p[1])).collect()).collect();
            buildings.extend(make_building(rings, *h, 0.0, &terrain, self.radius, half).map(|mut b| {
                b.info = Some(info.clone());
                b
            }));
        }
        for (tx, ty, layers) in &self.vector {
            let local = tile_to_local(&self.frame, *tx, *ty);
            if self.official.is_empty() {
                buildings.extend(read_osm_buildings(&self.frame, *tx, *ty, layers, &terrain, self.radius, half));
            }
            ground.extend(read_ground(layers, |p, extent| {
                let q = local(p, extent);
                [((q[0] + half) / (2.0 * half)) as f32, ((q[1] + half) / (2.0 * half)) as f32]
            }));
            for l in layers.iter().filter(|l| matches!(l.name.as_str(), "poi" | "housenumber")) {
                for f in l.features.iter().filter(|f| f.kind == GeomType::Point) {
                    let number = l.name == "housenumber";
                    let class = if number { "number" } else { l.str(f, "class").unwrap_or("") };
                    let name = if number { l.str(f, "housenumber") } else { l.str(f, "name:ko").or_else(|| l.str(f, "name")) };
                    let (Some(name), false) = (name, class == "bus") else { continue };
                    let at = local(f.parts[0][0], l.extent);
                    spots.push(Spot { name: name.to_string(), class: class.to_string(), sub: l.str(f, "subclass").unwrap_or("").to_string(), at });
                }
            }
            for l in layers.iter().filter(|l| matches!(l.name.as_str(), "poi" | "place")) {
                for f in l.features.iter().filter(|f| f.kind == GeomType::Point) {
                    let class = l.str(f, "class").unwrap_or("");
                    let (kind, rank) = match (l.name.as_str(), class) {
                        ("poi", "railway") => ("station", 0),
                        ("poi", "park") => ("park", 2),
                        ("poi", "school" | "college" | "town_hall") => ("poi", 3),
                        ("poi", "hospital") => ("poi", 3),
                        ("place", "suburb" | "quarter" | "neighbourhood" | "village" | "island") => ("place", 1),
                        _ => continue,
                    };
                    // 지하철 출입구("3번 출구")는 이름표에서 뺀다
                    if kind == "station" && l.str(f, "subclass").is_some_and(|s| s.contains("entrance")) {
                        continue;
                    }
                    let Some(name) = l.str(f, "name:ko").or_else(|| l.str(f, "name")) else { continue };
                    // 원자료에는 학원·의원도 학교·병원으로 들어 있어 이름으로 거른다
                    if kind == "poi" && !["학교", "대학", "병원", "청", "센터"].iter().any(|s| name.ends_with(s)) {
                        continue;
                    }
                    let p = local(f.parts[0][0], l.extent);
                    if p[0].abs().max(p[1].abs()) > self.radius {
                        continue;
                    }
                    let order = rank * 1000 + l.num(f, "rank").unwrap_or(500.0).min(999.0) as i32;
                    let y = terrain.height(p[0], p[1]);
                    labels.push((order, Label { name: name.to_string(), kind, x: p[0], y, z: p[1] }));
                }
            }
        }
        ground.sort_by_key(|g| g.code);
        labels.sort_by_key(|l| l.0);
        let mut seen = HashSet::new();
        let labels = labels
            .into_iter()
            .map(|l| l.1)
            .filter(|l| seen.insert(l.name.clone()))
            .take(40)
            .collect();
        let mut scene = Scene::from_buildings(self.frame, self.radius, terrain, buildings);
        scene.has_terrain = has_terrain;
        scene.ground = ground;
        scene.labels = labels;
        scene.spots = spots;
        scene
    }
}

/// 타일 안 좌표(0~extent) → 장면 좌표
fn tile_to_local(frame: &Frame, tx: u32, ty: u32) -> impl Fn([f64; 2], f64) -> [f64; 2] + '_ {
    move |p, extent| {
        let ll = tile_to_lonlat(tx as f64 + p[0] / extent, ty as f64 + p[1] / extent, VECTOR_ZOOM);
        frame.to_local(ll[0], ll[1])
    }
}

/// 고도 자료는 바닷가에서 몇 m씩 틀린다. 지도에 바다로 그려진 곳을 해수면(0 m)으로 맞추는 데 쓴다.
pub(crate) fn sea_rings(frame: &Frame, tx: u32, ty: u32, layers: &[Layer]) -> Vec<Vec<Vec<[f64; 2]>>> {
    let local = tile_to_local(frame, tx, ty);
    let water = layers.iter().filter(|l| l.name == "water");
    water
        .flat_map(|l| {
            let sea = l.features.iter().filter(|f| f.kind == GeomType::Polygon && l.str(f, "class") == Some("ocean"));
            sea.map(|f| f.parts.iter().map(|r| r.iter().map(|p| local(*p, l.extent)).collect()).collect()).collect::<Vec<_>>()
        })
        .collect()
}

pub(crate) fn read_osm_buildings(frame: &Frame, tx: u32, ty: u32, layers: &[Layer], terrain: &Terrain, radius: f64, half: f64) -> Vec<Building> {
    let local = tile_to_local(frame, tx, ty);
    let mut out = Vec::new();
    for l in layers.iter().filter(|l| l.name == "building") {
        for f in l.features.iter().filter(|f| f.kind == GeomType::Polygon) {
            // 부분별 입체 모형이 따로 있는 건물의 겉 윤곽은 건너뛴다
            if l.truthy(f, "hide_3d") {
                continue;
            }
            let h = l.num(f, "render_height").unwrap_or(DEFAULT_HEIGHT);
            let low = l.num(f, "render_min_height").unwrap_or(0.0);
            for rings in polygons(&f.parts, l.extent) {
                let rings = rings.into_iter().map(|r| r.into_iter().map(|p| local(p, l.extent)).collect()).collect();
                out.extend(make_building(rings, h, low, terrain, radius, half));
            }
        }
    }
    out
}

/// 지면 그림에 칠할 도형. to_unit은 (타일 안 좌표, extent)를 그림 좌표(0~1)로 바꾼다.
pub(crate) fn read_ground(layers: &[Layer], to_unit: impl Fn([f64; 2], f64) -> [f32; 2]) -> Vec<GroundShape> {
    let mut out = Vec::new();
    for l in layers.iter().filter(|l| !matches!(l.name.as_str(), "building" | "poi" | "place" | "housenumber")) {
        for f in &l.features {
            if let Some(code) = ground_code(l, f) {
                let parts = f.parts.iter().map(|r| r.iter().map(|p| to_unit(*p, l.extent)).collect()).collect();
                out.push(GroundShape { code, parts });
            }
        }
    }
    out
}

/// 고리를 타일 경계로 자르고 (바깥 + 구멍) 묶음으로 나눈다.
/// 이웃 타일과 겹치는 여유분을 잘라야 같은 건물이 두 번 생기지 않는다.
fn polygons(parts: &[Vec<[f64; 2]>], extent: f64) -> Vec<Vec<Vec<[f64; 2]>>> {
    let mut out: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
    let mut keep = false;
    for ring in parts {
        let outer = signed_area(ring) > 0.0;
        let clipped = clip_ring(ring, 0.0, extent);
        let ok = clipped.len() >= 3 && signed_area(&clipped).abs() > 1e-6;
        if outer {
            keep = ok;
            if ok {
                out.push(vec![clipped]);
            }
        } else if keep && ok {
            if let Some(last) = out.last_mut() {
                last.push(clipped);
            }
        }
    }
    out
}

/// 평면 윤곽(바깥 고리 + 구멍)과 높이로 건물 하나를 만든다. 너무 작거나 영역 밖이면 None.
pub fn make_building(
    mut rings: Vec<Vec<[f64; 2]>>,
    height: f64,
    low: f64,
    terrain: &Terrain,
    radius: f64,
    half: f64,
) -> Option<Building> {
    for (i, r) in rings.iter_mut().enumerate() {
        r.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.02);
        if (signed_area(r) > 0.0) != (i == 0) {
            r.reverse();
        }
    }
    if rings[0].len() < 3 {
        return None;
    }
    rings.retain(|r| r.len() >= 3);
    let area = rings.iter().map(|r| signed_area(r)).sum::<f64>();
    if area < 4.0 {
        return None;
    }
    let mut bbox = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in &rings[0] {
        bbox = [bbox[0].min(p[0]), bbox[1].min(p[1]), bbox[2].max(p[0]), bbox[3].max(p[1])];
    }
    let c = [(bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0];
    let reach = c[0].abs().max(c[1].abs());
    if reach > half {
        return None;
    }
    let hs: Vec<f64> = rings[0].iter().map(|p| terrain.height(p[0], p[1])).collect();
    let ground = hs.iter().sum::<f64>() / hs.len() as f64;
    let lowest = hs.iter().copied().fold(f64::MAX, f64::min);
    let height = height.max(low + 1.0).max(2.5);

    let holes: Vec<u32> = rings[..rings.len() - 1]
        .iter()
        .scan(0, |n, r| {
            *n += r.len() as u32;
            Some(*n)
        })
        .collect();
    let mut roof = Vec::new();
    earcut::Earcut::new().earcut(rings.iter().flatten().copied(), &holes, &mut roof);

    Some(Building {
        rings,
        roof,
        ground,
        bottom: if low > 0.0 { ground + low } else { lowest - 1.0 },
        top: ground + height,
        original_height: height,
        height_known: (height - DEFAULT_HEIGHT).abs() > 1e-6,
        inner: reach <= radius,
        area,
        bbox,
        info: None,
    })
}

/// 지면 도형의 종류 번호. 작은 번호부터 아래에 깔린다. 색은 화면 쪽(JS)이 정한다.
fn ground_code(l: &Layer, f: &mvt::Feature) -> Option<u32> {
    let class = l.str(f, "class").unwrap_or("");
    let polygon = f.kind == GeomType::Polygon;
    match (l.name.as_str(), polygon) {
        ("landuse", true) => match class {
            "school" | "university" | "college" | "kindergarten" | "hospital" => Some(1),
            "commercial" | "retail" | "industrial" => Some(2),
            "stadium" | "pitch" | "playground" | "track" => Some(6),
            _ => None,
        },
        ("landcover", true) => match class {
            "wood" => Some(4),
            "grass" | "farmland" => Some(3),
            "sand" => Some(7),
            _ => None,
        },
        ("park", true) => Some(5),
        ("water", true) => Some(10),
        ("waterway", false) if f.kind == GeomType::Line => Some(11),
        ("transportation", _) => {
            if l.str(f, "brunnel") == Some("tunnel") {
                return None;
            }
            if polygon {
                return Some(20);
            }
            Some(match class {
                "path" | "track" => 21,
                "service" => 22,
                "minor" | "tertiary" => 23,
                "primary" | "secondary" => 24,
                "motorway" | "trunk" => 25,
                "rail" => 26,
                _ => return None,
            })
        }
        _ => None,
    }
}

impl Scene {
    pub fn from_buildings(frame: Frame, radius: f64, terrain: Terrain, buildings: Vec<Building>) -> Self {
        let mut s = Scene {
            frame,
            radius,
            half: terrain.half,
            has_terrain: true,
            index: GridIndex::new(terrain.half, &buildings),
            terrain,
            buildings,
            ground: vec![],
            labels: vec![],
            spots: vec![],
            top: 0.0,
        };
        s.update_top();
        s
    }

    fn update_top(&mut self) {
        self.top = self.buildings.iter().map(|b| b.top).fold(self.terrain.max, f64::max);
    }

    pub fn building_mesh(&self) -> Mesh {
        let mut m = Mesh::default();
        for (i, b) in self.buildings.iter().enumerate() {
            m.add_building(i as f32, b.seed(&self.frame), b);
        }
        m
    }

    /// 건물 안에 든 가게·시설·번지. 벽에 걸쳐 찍힌 것도 1.5 m까지는 그 건물로 본다
    pub fn spots_in(&self, id: usize) -> Vec<&Spot> {
        let b = &self.buildings[id];
        let near = |p: [f64; 2]| {
            let e = 1.5;
            p[0] > b.bbox[0] - e && p[0] < b.bbox[2] + e && p[1] > b.bbox[1] - e && p[1] < b.bbox[3] + e
                && [[0.0, 0.0], [e, 0.0], [-e, 0.0], [0.0, e], [0.0, -e]].iter().any(|d| point_in_rings([p[0] + d[0], p[1] + d[1]], &b.rings))
        };
        self.spots.iter().filter(|s| near(s.at)).collect()
    }

    pub fn stats(&self) -> Stats {
        let inner = || self.buildings.iter().filter(|b| b.inner);
        Stats {
            buildings: inner().count(),
            height_known: inner().filter(|b| b.height_known).count(),
            tallest: inner().map(|b| b.height()).fold(0.0, f64::max),
            terrain: self.has_terrain,
            elev_min: self.terrain.min,
            elev_max: self.terrain.max,
        }
    }

    pub fn top(&self) -> f64 {
        self.top
    }

    pub fn set_height(&mut self, id: usize, height: f64) {
        if let Some(b) = self.buildings.get_mut(id) {
            // 떠 있는 부분은 아랫면보다 낮아질 수 없다
            b.top = (b.ground + height).max(b.bottom + 1.0);
        }
        self.update_top();
    }
}
