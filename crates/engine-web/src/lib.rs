//! JS에서 부르는 창구. 무거운 일은 모두 engine-core가 한다.

mod render;
mod shaders;
mod sky_api;
mod sky_render;
mod sky_shaders;
mod stream;

use engine_core::camera::Camera;
use engine_core::raycast::Hit;
use engine_core::scene::{GroundShape, Scene, SceneBuilder, DEM_ZOOM, VECTOR_ZOOM};
use engine_core::sun::{self, Date};
use engine_core::{glb, shade, FLOOR_HEIGHT};
use render::{Renderer, View};
use serde_json::json;
use wasm_bindgen::prelude::*;

fn ground_index(g: &[GroundShape]) -> Vec<u32> {
    let mut v = Vec::new();
    for g in g {
        v.extend([g.code, g.parts.len() as u32]);
        v.extend(g.parts.iter().map(|p| p.len() as u32));
    }
    v
}
fn ground_points(g: &[GroundShape]) -> Vec<f32> {
    g.iter().flat_map(|g| &g.parts).flatten().flatten().copied().collect()
}

fn err(e: impl ToString) -> JsError {
    JsError::new(&e.to_string())
}

#[wasm_bindgen]
pub struct Engine {
    r: Renderer,
    builder: Option<SceneBuilder>,
    scene: Option<Scene>,
    cam: Camera,
    size: (i32, i32),
    date: Date,
    sun: [f64; 3],
    shadows: bool,
    heat: bool,
    selected: Option<Hit>,
    /// 고른 건물의 경도·위도
    picked: Option<[f64; 2]>,
    s: sky_api::SkyState,
    c: stream::Chunks,
    /// 지도와 하늘 사이를 나는 중: (어디쯤인가 0~1, 내려오는 각도)
    flight: Option<(f64, f64)>,
}

#[wasm_bindgen]
impl Engine {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: web_sys::HtmlCanvasElement, shadow_size: i32) -> Result<Engine, JsError> {
        console_error_panic_hook::set_once();
        let opt = web_sys::WebGlContextAttributes::new();
        opt.set_antialias(true);
        opt.set_alpha(true);
        opt.set_power_preference(web_sys::WebGlPowerPreference::HighPerformance);
        let ctx = canvas
            .get_context_with_context_options("webgl2", &opt)
            .ok()
            .flatten()
            .and_then(|c| c.dyn_into::<web_sys::WebGl2RenderingContext>().ok())
            .ok_or_else(|| err("이 브라우저는 WebGL2를 지원하지 않습니다"))?;
        let r = Renderer::new(glow::Context::from_webgl2_context(ctx), shadow_size).map_err(err)?;
        let s = sky_api::SkyState::new(&r).map_err(err)?;
        Ok(Engine {
            r,
            s,
            builder: None,
            scene: None,
            cam: Camera { look: None, target: [0.0; 3], yaw: 25.0, pitch: 42.0, dist: 1500.0, aspect: 1.0 },
            size: (1, 1),
            date: Date { year: 2026, month: 12, day: 22 },
            sun: [0.0, 1.0, 0.0],
            shadows: true,
            heat: false,
            selected: None,
            picked: None,
            c: stream::Chunks::default(),
            flight: None,
        })
    }

    // ---- 장면 만들기 ----

    /// 필요한 타일 목록을 돌려준다. 이후 add_*로 채우고 build를 부른다.
    pub fn begin(&mut self, lat: f64, lon: f64, radius: f64) -> String {
        let b = SceneBuilder::new(lat, lon, radius);
        let out = json!({
            "vector": { "z": VECTOR_ZOOM, "tiles": b.vector_tiles() },
            "dem": { "z": DEM_ZOOM, "tiles": b.dem_tiles() },
        });
        self.builder = Some(b);
        out.to_string()
    }

    pub fn add_vector(&mut self, x: u32, y: u32, bytes: &[u8]) -> Result<(), JsError> {
        self.builder.as_mut().ok_or_else(|| err("begin을 먼저 부르세요"))?.add_vector(x, y, bytes).map_err(err)
    }

    pub fn add_dem(&mut self, x: u32, y: u32, png: &[u8]) -> Result<(), JsError> {
        self.builder.as_mut().ok_or_else(|| err("begin을 먼저 부르세요"))?.add_dem(x, y, png).map_err(err)
    }

    /// V-World 건물 목록(GeoJSON feature 배열)으로 건물을 대신한다. 받은 건물 수를 돌려준다.
    pub fn add_official(&mut self, features: &str) -> Result<usize, JsError> {
        self.builder.as_mut().ok_or_else(|| err("begin을 먼저 부르세요"))?.add_official(features).map_err(err)
    }

    /// keep이면 보던 자리와 방향, 고른 건물을 그대로 두고 장면만 그 둘레로 옮긴다.
    pub fn build(&mut self, keep: bool) -> Result<String, JsError> {
        let mut s = self.builder.take().ok_or_else(|| err("begin을 먼저 부르세요"))?.build();
        let old = self.scene.as_ref().map(|s| s.frame).filter(|_| keep);
        if old.is_none() {
            self.c.edits.clear();
        }
        for (ll, height) in &self.c.edits {
            let p = s.frame.to_local(ll[0], ll[1]);
            let same = |b: &engine_core::scene::Building| (b.center()[0] - p[0]).hypot(b.center()[1] - p[1]) < 1.0;
            if let Some(i) = s.buildings.iter().position(same) {
                s.set_height(i, *height);
            }
        }
        self.r.set_terrain(&s.terrain.mesh()).map_err(err)?;
        self.r.set_buildings(&s.building_mesh()).map_err(err)?;
        let out = json!({ "stats": s.stats(), "labels": s.labels, "half": s.half }).to_string();
        let (y, dist) = (s.terrain.height(0.0, 0.0), s.radius * 2.5);
        self.scene = Some(s);
        if let Some(f) = old {
            self.rebase(f);
        } else {
            self.selected = None;
            self.cam.target = [0.0, y, 0.0];
            self.cam.dist = dist;
            self.sky_reset().map_err(err)?;
        }
        Ok(out)
    }

    fn scene(&self) -> Result<&Scene, JsError> {
        self.scene.as_ref().ok_or_else(|| err("아직 만든 지도가 없습니다"))
    }

    /// 지면 도형: [종류, 부분 수, 점 수…]의 반복
    pub fn ground_index(&self) -> Vec<u32> {
        self.scene.as_ref().map_or(vec![], |s| ground_index(&s.ground))
    }

    /// 지면 도형의 점 (x, y가 번갈아, 0~1)
    pub fn ground_points(&self) -> Vec<f32> {
        self.scene.as_ref().map_or(vec![], |s| ground_points(&s.ground))
    }

    /// photo: 위성사진이면 true. 지붕과 벽도 그 색으로 칠한다
    pub fn set_ground(&mut self, img: &JsValue, photo: bool) {
        self.r.set_ground(img, photo);
    }

    // ---- 태양 ----

    /// 날짜와 시각(KST 분)을 정하고 태양 위치를 돌려준다.
    pub fn set_time(&mut self, year: i32, month: u32, day: u32, minute: f64) -> Result<Vec<f64>, JsError> {
        let f = self.scene()?.frame;
        self.date = Date { year, month, day };
        let p = sun::position(f.lat0, f.lon0, self.date, minute);
        self.sun = p.dir();
        self.r.invalidate_shadow();
        Ok(vec![p.azimuth, p.elevation])
    }

    /// 그날의 일출·일몰과 10분마다의 고도
    pub fn sun_path(&self) -> Result<String, JsError> {
        let f = self.scene()?.frame;
        let curve: Vec<f64> = (0..=144)
            .map(|i| sun::position(f.lat0, f.lon0, self.date, i as f64 * 10.0).elevation)
            .collect();
        let (rise, set) = sun::rise_set(f.lat0, f.lon0, self.date).unwrap_or((0.0, 1440.0));
        Ok(json!({ "rise": rise, "set": set, "curve": curve }).to_string())
    }

    // ---- 분석 ----

    /// 그날 from~to분의 일조 지도를 만들고 요약을 돌려준다.
    pub fn compute_heat(&mut self, from: i32, to: i32) -> Result<String, JsError> {
        let s = self.scene()?;
        let h = s.heatmap(self.date, from, to);
        let span = (h.to - h.from) as f32;
        let shade: Vec<u8> = h.minutes.iter().map(|&m| (255.0 * (1.0 - m as f32 / span)) as u8).collect();
        let share = s.sunny_share(&h, 240);
        self.r.set_heat(h.n, &shade);
        Ok(json!({ "sunny_share": share, "cell": 2.0 * s.half / h.n as f64 }).to_string())
    }

    /// 화면 위치(CSS 픽셀 비율 0~1)를 눌러 고른다. 고른 것이 없으면 빈 문자열.
    pub fn select_at(&mut self, u: f64, v: f64) -> Result<String, JsError> {
        let d = self.cam.ray(u * 2.0 - 1.0, 1.0 - v * 2.0);
        let s = self.scene()?;
        let hit = s.pick(self.cam.eye(), d);
        self.picked = hit.and_then(|h| h.building).map(|i| {
            let c = s.buildings[i].center();
            s.frame.to_lonlat(c[0], c[1])
        });
        self.selected = hit;
        self.report()
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
    }

    /// 고른 곳의 일조 보고서 (지금 날짜 기준)
    pub fn report(&self) -> Result<String, JsError> {
        let s = self.scene()?;
        let Some(h) = self.selected else { return Ok(String::new()) };
        let samples = shade::sun_samples(s, self.date);
        let ll = s.frame.to_lonlat(h.pos[0], h.pos[2]);
        let mut out = json!({
            "lon": ll[0], "lat": ll[1], "at": h.pos,
            "elev": s.terrain.height(h.pos[0], h.pos[2]),
            "date": [self.date.year, self.date.month as i32, self.date.day as i32],
        });
        if let Some(id) = h.building {
            let b = &s.buildings[id];
            // 지붕을 누르면 남쪽을 가장 넓게 보는 벽을 대신 살핀다
            let roof = h.normal[1] > 0.5;
            let (p, n) = if roof { s.south_wall(id) } else { ([h.pos[0], h.pos[2]], h.normal) };
            let y = if roof { b.ground.max(b.bottom) + 1.5 } else { h.pos[1] };
            // 실제로 잰 자리
            out["at"] = json!([p[0], y, p[1]]);
            out["exposure"] = json!(s.exposure([p[0], y, p[1]], n, &samples));
            out["floors"] = json!(s.floors(id, [p[0], y, p[1]], n, &samples));
            // 이름을 찾을 때 쓰는 자리: 건물 안쪽 점과 남서·북동 모서리
            let ll = |p: [f64; 2]| s.frame.to_lonlat(p[0], p[1]);
            let (inside, sw, ne) = (ll(b.inside()), ll([b.bbox[0], b.bbox[3]]), ll([b.bbox[2], b.bbox[1]]));
            out["building"] = json!({
                "info": b.info, "spots": s.spots_in(id),
                "inside": [inside[1], inside[0]], "box": [sw[1], sw[0], ne[1], ne[0]],
                "height": b.height(), "original": b.original_height, "known": b.height_known,
                "area": b.area, "floors": (b.height() / FLOOR_HEIGHT).round().max(1.0),
                "wall": (n[0].atan2(-n[2]).to_degrees()).rem_euclid(360.0),
                "roof": roof, "floor": ((y - b.ground) / FLOOR_HEIGHT).floor().max(0.0) + 1.0,
            });
        } else {
            out["exposure"] = json!(s.exposure(h.pos, h.normal, &samples));
        }
        Ok(out.to_string())
    }

    /// 고른 건물의 높이를 바꾼다 (0 이하면 원래대로)
    pub fn set_selected_height(&mut self, height: f64) -> Result<(), JsError> {
        let Some((id, mut hit)) = self.selected.and_then(|h| Some((h.building?, h))) else { return Ok(()) };
        let s = self.scene.as_mut().ok_or_else(|| err("아직 만든 지도가 없습니다"))?;
        let h = if height > 0.0 { height } else { s.buildings[id].original_height };
        s.set_height(id, h);
        if let Some(p) = self.picked {
            self.c.edits.retain(|e| e.0 != p);
            if height > 0.0 {
                self.c.edits.push((p, h));
            }
        }
        // 고른 자리가 잘려 나가면 새 꼭대기 층으로 내린다
        let b = &s.buildings[id];
        hit.pos[1] = if hit.normal[1] > 0.5 { b.top } else { hit.pos[1].min((b.top - 1.0).max(b.bottom)) };
        self.selected = Some(hit);
        self.r.set_buildings(&s.building_mesh()).map_err(err)
    }

    // ---- 화면 ----

    /// px: CSS 픽셀 하나의 실제 픽셀 수
    pub fn resize(&mut self, w: i32, h: i32, px: f32) {
        self.s.px = px;
        self.size = (w.max(1), h.max(1));
        self.cam.aspect = self.size.0 as f64 / self.size.1 as f64;
    }
    pub fn set_modes(&mut self, shadows: bool, heat: bool) {
        self.shadows = shadows;
        self.heat = heat;
    }
    pub fn orbit(&mut self, dyaw: f64, dpitch: f64) {
        self.cam.orbit(dyaw, dpitch);
    }
    pub fn pan(&mut self, dx: f64, dy: f64) {
        let old = self.cam.target;
        self.cam.pan(dx, dy);
        let t = self.cam.target;
        // 아직 지도가 없는 곳으로는 나가지 않고 그 가장자리를 따라 움직인다
        let to = [[t[0], t[2]], [t[0], old[2]], [old[0], t[2]]];
        self.cam.target = to.into_iter().find_map(|p| Some([p[0], self.ground_at(p[0], p[1])?, p[1]])).unwrap_or(old);
    }
    pub fn zoom(&mut self, factor: f64) {
        let max = self.scene.as_ref().map_or(5000.0, |s| s.half * 6.0);
        self.cam.zoom(factor, max);
    }
    /// 화면에 보이는 [방위, 내려다보는 각도]. 나는 중이면 그때그때의 값
    pub fn view_heading(&self) -> Vec<f64> {
        let c = self.map_camera();
        vec![c.yaw, c.pitch]
    }
    /// [방위, 내려다보는 각도, 거리, 중심 x, 중심 z]
    pub fn camera(&self) -> Vec<f64> {
        vec![self.cam.yaw, self.cam.pitch, self.cam.dist, self.cam.target[0], self.cam.target[2]]
    }
    pub fn set_camera(&mut self, yaw: f64, pitch: f64, dist: f64, x: f64, z: f64) {
        let Some(s) = &self.scene else { return };
        self.cam.yaw = yaw.rem_euclid(360.0);
        self.cam.pitch = pitch.clamp(8.0, 90.0);
        self.cam.dist = dist.clamp(40.0, s.half * 6.0);
        let keep = self.cam.target[1];
        let (x, z) = if self.ground_at(x, z).is_some() { (x, z) } else { (x.clamp(-s.half, s.half), z.clamp(-s.half, s.half)) };
        self.cam.target = [x, self.ground_at(x, z).unwrap_or(keep), z];
    }
    /// 이름표들의 화면 위치: 점마다 (x 0~1, y 0~1, 앞에 있으면 1). 입력은 x, y, z 반복.
    pub fn project(&self, pts: &[f64]) -> Vec<f32> {
        let m = self.map_camera().view_proj(self.scene.as_ref().map_or(1000.0, |s| s.half));
        pts.chunks_exact(3)
            .flat_map(|p| {
                let r = |i: usize| m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i];
                let w = r(3);
                [(r(0) / w * 0.5 + 0.5) as f32, (0.5 - r(1) / w * 0.5) as f32, (w > 0.0) as u8 as f32]
            })
            .collect()
    }

    pub fn render(&mut self) {
        if self.s.on && self.flight.is_none() {
            self.render_sky();
            return;
        }
        let Some(s) = &self.scene else { return };
        let chunks = self.c.draws(&s.frame);
        let (low, high) = self.c.range(s.terrain.min, s.top());
        let cam = self.map_camera();
        let view = View {
            camera: &cam,
            width: self.size.0,
            height: self.size.1,
            sun: self.sun,
            half: s.half,
            radius: s.radius,
            low: low - 40.0,
            high,
            selected: self.selected.and_then(|h| h.building).map_or(-9.0, |i| i as f32),
            shadows: self.shadows,
            heat: self.heat,
            chunks: &chunks,
            focus: self.focus(),
            reach: self.c.reach,
        };
        self.r.render(&view, None);
    }

    pub fn export_glb(&self, ground_png: &[u8]) -> Result<Vec<u8>, JsError> {
        Ok(glb::export(self.scene()?, ground_png))
    }
}
