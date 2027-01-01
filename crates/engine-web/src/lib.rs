//! JS에서 부르는 창구. 무거운 일은 모두 engine-core가 한다.

mod render;
mod shaders;
mod sky_api;
mod sky_render;
mod sky_shaders;

use engine_core::camera::Camera;
use engine_core::raycast::Hit;
use engine_core::scene::{Scene, SceneBuilder, DEM_ZOOM, VECTOR_ZOOM};
use engine_core::sun::{self, Date};
use engine_core::{glb, shade, FLOOR_HEIGHT};
use render::{Renderer, View};
use serde_json::json;
use wasm_bindgen::prelude::*;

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
    s: sky_api::SkyState,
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

    pub fn build(&mut self) -> Result<String, JsError> {
        let s = self.builder.take().ok_or_else(|| err("begin을 먼저 부르세요"))?.build();
        self.r.set_terrain(&s.terrain.mesh()).map_err(err)?;
        self.r.set_buildings(&s.building_mesh()).map_err(err)?;
        self.selected = None;
        self.cam.target = [0.0, s.terrain.height(0.0, 0.0), 0.0];
        self.cam.dist = s.radius * 2.5;
        let out = json!({ "stats": s.stats(), "labels": s.labels, "half": s.half }).to_string();
        self.scene = Some(s);
        self.sky_reset().map_err(err)?;
        Ok(out)
    }

    fn scene(&self) -> Result<&Scene, JsError> {
        self.scene.as_ref().ok_or_else(|| err("아직 만든 지도가 없습니다"))
    }

    /// 지면 도형: [종류, 부분 수, 점 수…]의 반복
    pub fn ground_index(&self) -> Vec<u32> {
        let mut v = Vec::new();
        for g in self.scene.iter().flat_map(|s| &s.ground) {
            v.extend([g.code, g.parts.len() as u32]);
            v.extend(g.parts.iter().map(|p| p.len() as u32));
        }
        v
    }

    /// 지면 도형의 점 (x, y가 번갈아, 0~1)
    pub fn ground_points(&self) -> Vec<f32> {
        let g = self.scene.iter().flat_map(|s| &s.ground);
        g.flat_map(|g| &g.parts).flatten().flatten().copied().collect()
    }

    pub fn set_ground(&mut self, canvas: &web_sys::HtmlCanvasElement) {
        self.r.set_ground(canvas);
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
        self.selected = self.scene()?.pick(self.cam.eye(), d);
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
            out["building"] = json!({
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
        if let Some(s) = &self.scene {
            self.cam.pan(dx, dy, s.half);
            self.cam.target[1] = s.terrain.height(self.cam.target[0], self.cam.target[2]);
        }
    }
    pub fn zoom(&mut self, factor: f64) {
        let max = self.scene.as_ref().map_or(5000.0, |s| s.half * 6.0);
        self.cam.zoom(factor, max);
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
        let (x, z) = (x.clamp(-s.half, s.half), z.clamp(-s.half, s.half));
        self.cam.target = [x, s.terrain.height(x, z), z];
    }
    /// 이름표들의 화면 위치: 점마다 (x 0~1, y 0~1, 앞에 있으면 1). 입력은 x, y, z 반복.
    pub fn project(&self, pts: &[f64]) -> Vec<f32> {
        let m = self.cam.view_proj(self.scene.as_ref().map_or(1000.0, |s| s.half));
        pts.chunks_exact(3)
            .flat_map(|p| {
                let r = |i: usize| m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i];
                let w = r(3);
                [(r(0) / w * 0.5 + 0.5) as f32, (0.5 - r(1) / w * 0.5) as f32, (w > 0.0) as u8 as f32]
            })
            .collect()
    }

    pub fn render(&mut self) {
        if self.s.on {
            self.render_sky();
            return;
        }
        let Some(s) = &self.scene else { return };
        let view = View {
            camera: &self.cam,
            width: self.size.0,
            height: self.size.1,
            sun: self.sun,
            half: s.half,
            radius: s.radius,
            low: s.terrain.min - 40.0,
            high: s.top(),
            selected: self.selected.and_then(|h| h.building).map_or(-9.0, |i| i as f32),
            shadows: self.shadows,
            heat: self.heat,
        };
        self.r.render(&view, None);
    }

    pub fn export_glb(&self, ground_png: &[u8]) -> Result<Vec<u8>, JsError> {
        Ok(glb::export(self.scene()?, ground_png))
    }
}
