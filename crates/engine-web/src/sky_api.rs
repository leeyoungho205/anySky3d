//! 하늘 보기: 한 자리에 서서 해·달·별을 보는 기능의 JS 창구.

use crate::render::View;
use crate::sky_render::{SkyRenderer, SkyView};
use crate::stream::EYE;
use crate::{err, Engine};
use engine_core::atmosphere::{limiting_magnitude, Atmosphere, SkyLight};
use engine_core::camera::{Camera, Look};
use engine_core::far::{far_tiles, FarTerrain, Skyline, FAR_ZOOM};
use engine_core::geo::{point_in_rings, Frame};
use engine_core::sky::{self, Sky, Time, Vec3};
use engine_core::sun::Date;
use engine_core::terrain::DemTile;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const STARS: &[u8] = include_bytes!("../../engine-core/data/stars.bin");
const LINES: &[u8] = include_bytes!("../../engine-core/data/lines.bin");
const NAMES: &str = include_str!("../../engine-core/data/names.json");
/// 해 윗가장자리가 지평선에 닿을 때 해 중심의 높이(사인값)
const EDGE: f64 = -0.00466;
const DIRS: [&str; 8] = ["북", "북동", "동", "남동", "남", "남서", "서", "북서"];

#[derive(Deserialize)]
struct Name {
    name: String,
    kind: String,
    ra: f64,
    dec: f64,
    mag: f64,
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Options {
    /// 산과 건물을 그린다. 끄면 평평한 지평선
    land: bool,
    /// 대기가 있다. 끄면 낮에도 별이 보인다
    air: bool,
    constellations: bool,
    /// 별 궤적 길이(시간)
    trail: f64,
    /// 달을 몇 배로 크게 그릴지
    moon: f64,
    /// 오늘, 동지, 춘·추분, 하지에 해가 지나는 길
    paths: bool,
    /// 천구의 적도와 황도
    circles: bool,
}
impl Default for Options {
    fn default() -> Self {
        Options { land: true, air: true, constellations: false, trail: 0.0, moon: 1.0, paths: false, circles: false }
    }
}

pub struct SkyState {
    gpu: SkyRenderer,
    atmo: Atmosphere,
    light: SkyLight,
    light_alt: f64,
    names: Vec<Name>,
    now: Option<Sky>,
    minute: f64,
    pub look: Look,
    yaw: f64,
    alt: f64,
    pub on: bool,
    opt: Options,
    far_tiles: HashMap<(u32, u32), DemTile>,
    far: Option<FarTerrain>,
    skyline: Skyline,
    limit: f64,
    trail: f64,
    /// 해돋이 방위 표시: (이름, 방향)
    marks: Vec<(String, Vec3)>,
    pub px: f32,
}

fn unpack(b: &[u8]) -> Vec3 {
    let v = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as f64;
    sky::from_radec(v(0) / 65536.0 * 360.0, v(2) / 65535.0 * 180.0 - 90.0)
}

impl SkyState {
    pub fn new(r: &crate::render::Renderer) -> Result<Self, String> {
        let stars: Vec<f32> = STARS
            .chunks_exact(6)
            .flat_map(|b| {
                let d = unpack(b);
                [d[0] as f32, d[1] as f32, d[2] as f32, b[4] as f32 / 25.0 - 2.0, b[5] as f32 / 100.0 - 0.4]
            })
            .collect();
        let lines: Vec<f32> = LINES.chunks_exact(4).flat_map(unpack).map(|v| v as f32).collect();
        let atmo = Atmosphere::default();
        Ok(SkyState {
            gpu: SkyRenderer::new(r, &stars, &lines)?,
            light: atmo.light(10.0),
            light_alt: f64::NAN,
            atmo,
            names: serde_json::from_str(NAMES).map_err(|e| e.to_string())?,
            now: None,
            minute: 0.0,
            look: Look { eye: [0.0, EYE, 0.0], fov: 60.0 },
            yaw: 90.0,
            alt: 10.0,
            on: false,
            opt: Options::default(),
            far_tiles: HashMap::new(),
            far: None,
            skyline: Skyline::flat(),
            limit: 0.0,
            trail: 0.0,
            marks: vec![],
            px: 1.0,
        })
    }
    pub fn far_frame(&self) -> Option<Frame> {
        self.far.as_ref().map(|f| f.frame)
    }
    pub fn heading(&self) -> f64 {
        self.yaw
    }
}

impl Engine {
    fn place(&self) -> Result<(f64, f64), JsError> {
        let s = self.scene()?;
        let ll = s.frame.to_lonlat(self.s.look.eye[0], self.s.look.eye[2]);
        Ok((ll[1], ll[0]))
    }
    fn update_skyline(&mut self) {
        self.s.skyline = if self.s.opt.land { Skyline::new(self.s.look.eye, self.scene.as_ref(), self.s.far.as_ref(), &self.scene.as_ref().map_or(vec![], |s| self.c.roofs(&s.frame))) } else { Skyline::flat() };
    }
    /// 새 장면을 만든 뒤: 눈을 가운데 세우고 먼 지형을 비운다
    pub(crate) fn sky_reset(&mut self) -> Result<(), String> {
        self.s.far = None;
        self.s.far_tiles.clear();
        self.s.gpu.set_far(&self.r, None)?;
        self.stand(0.0, 0.0);
        Ok(())
    }
    /// 그 자리의 땅(건물 안이면 옥상)에 선다
    fn stand(&mut self, x: f64, z: f64) {
        let Some(s) = &self.scene else { return };
        let ground = s.terrain.height(x, z);
        let roof = s.buildings.iter().filter(|b| point_in_rings([x, z], &b.rings)).map(|b| b.top).fold(ground, f64::max);
        self.s.look.eye = [x, roof + EYE, z];
        self.update_skyline();
    }
    /// 보통 하늘에서 해의 고도가 이보다 낮으면 별 궤적을 남긴다
    fn night_minutes(&self, lat: f64, lon: f64, max: f64) -> f64 {
        let mut m = 0.0;
        while m < max {
            if Sky::new(lat, lon, Time::kst(self.date, self.s.minute - m - 5.0)).sun().true_alt > -8.0 {
                break;
            }
            m += 5.0;
        }
        m.min(max)
    }
    fn update_sky(&mut self) -> Result<(), JsError> {
        let (lat, lon) = self.place()?;
        let now = Sky::new(lat, lon, Time::kst(self.date, self.s.minute));
        let (sun, moon) = (now.sun(), now.moon());
        if (sun.alt - self.s.light_alt).abs() > 0.02 || self.s.light_alt.is_nan() {
            self.s.light = self.s.atmo.light(sun.alt);
            self.s.light_alt = sun.alt;
            self.s.gpu.set_light(&self.r, &self.s.light);
        }
        self.s.limit = if self.s.opt.air { limiting_magnitude(sun.true_alt, now.moon_lit(), moon.alt) } else { 6.0 };
        let max = self.s.opt.trail * 60.0;
        self.s.trail = if max <= 0.0 { 0.0 } else if self.s.opt.air { self.night_minutes(lat, lon, max) } else { max };
        let planets: Vec<f32> = (0..5)
            .flat_map(|i| {
                let b = now.planet(i);
                let d = sky::dir(b.az, b.true_alt);
                [d[0] as f32, d[1] as f32, d[2] as f32, b.mag as f32, [0.9, 0.6, 1.5, 0.8, 1.0][i]]
            })
            .collect();
        self.s.gpu.set_planets(&self.r, &planets);
        self.s.now = Some(now);
        self.update_paths(lat);
        Ok(())
    }
    fn update_paths(&mut self, lat: f64) {
        let mut v: Vec<f32> = Vec::new();
        let mut add = |pts: &[Vec3], c: [f32; 4], dash: bool| {
            for (i, w) in pts.windows(2).enumerate() {
                if !dash || i % 2 == 0 {
                    v.extend(w[0].iter().chain(&w[1]).map(|x| *x as f32).chain(c));
                }
            }
        };
        self.s.marks.clear();
        if self.s.opt.paths {
            let y = self.date.year;
            let at = |m, d| sky::sun_declination(Time::kst(Date { year: y, month: m, day: d }, 720.0));
            let today = sky::sun_declination(Time::kst(self.date, self.s.minute));
            for (name, dec, c) in [
                ("하지", at(6, 21), [1.0, 0.45, 0.35, 0.85]),
                ("춘분·추분", at(3, 21), [0.45, 0.85, 0.55, 0.85]),
                ("동지", at(12, 22), [0.45, 0.70, 1.0, 0.85]),
                ("이날", today, [1.0, 0.80, 0.25, 1.0]),
            ] {
                let pts = sky::diurnal_circle(lat, dec, 240);
                add(&pts, c, name == "이날");
                if let Some(w) = pts.windows(2).find(|w| w[0][1] < EDGE && w[1][1] >= EDGE) {
                    let k = (EDGE - w[0][1]) / (w[1][1] - w[0][1]);
                    let d: Vec3 = std::array::from_fn(|i| w[0][i] + (w[1][i] - w[0][i]) * k);
                    self.s.marks.push((format!("{name} {:.0}°", sky::azalt(d).0), d));
                }
            }
        }
        if self.s.opt.circles {
            let now = self.s.now.unwrap();
            add(&sky::diurnal_circle(lat, 0.0, 240), [0.55, 0.80, 1.0, 0.7], true);
            let e: Vec<Vec3> = (0..=240).map(|i| sky::refract(now.ecliptic_point(i as f64 * 1.5))).collect();
            add(&e, [1.0, 0.78, 0.35, 0.7], true);
        }
        self.s.gpu.set_paths(&self.r, &v);
    }

    pub(crate) fn sky_camera(&self) -> Camera {
        let mut cam = self.cam;
        cam.look = Some(self.s.look);
        cam.yaw = self.s.yaw;
        cam.pitch = -self.s.alt;
        cam
    }

    fn onto_screen(&self) -> impl Fn(Vec3) -> [f32; 3] {
        let cam = self.sky_camera();
        let (r, u, f) = cam.axes();
        let (t, aspect) = (cam.tan_half(), cam.aspect);
        move |d| {
            let dot = |a: Vec3| a[0] * d[0] + a[1] * d[1] + a[2] * d[2];
            let w = dot(f);
            let (x, y) = (dot(r) / w / (t * aspect), dot(u) / w / t);
            [(x * 0.5 + 0.5) as f32, (0.5 - y * 0.5) as f32, (w > 0.05) as u8 as f32]
        }
    }

    pub(crate) fn render_sky(&mut self) {
        let (Some(scene), Some(now)) = (&self.scene, self.s.now) else { return };
        let cam = self.sky_camera();
        let chunks = self.c.draws(&scene.frame);
        let (low, high) = self.c.range(scene.terrain.min, scene.top());
        let (sun, moon) = (now.sun(), now.moon());
        let t = self.s.atmo.extinction_at(moon.alt);
        let lit = now.moon_lit();
        let v = SkyView {
            camera: &cam,
            width: self.size.0,
            height: self.size.1,
            px: self.s.px,
            sun: sun.dir,
            moon: moon.dir,
            moon_pole: now.ecliptic_pole(),
            moon_light: now.moon_light(),
            moon_radius: (1737.4 / moon.dist) * self.s.opt.moon,
            moon_tint: if self.s.opt.air { t.map(|v| v.powf(0.6) * 1.15) } else { [1.1; 3] },
            moonlight: (lit.powi(2) * moon.alt.to_radians().sin().max(0.0).sqrt()) as f32,
            light: &self.s.light,
            air: self.s.opt.air as u8 as f32,
            limit: self.s.limit as f32,
            precession: precession_of(&now),
            equator: now.equator_matrix(),
            trail: (self.s.trail / 1436.07 * std::f64::consts::TAU) as f32,
            constellations: self.s.opt.constellations,
            land: self.s.opt.land,
            far_off: self.s.far_frame().map_or([0.0; 2], |f| scene.frame.to_local(f.lon0, f.lat0).map(|v| v as f32)),
            near: scene.half as f32,
        };
        self.s.gpu.render(&self.r, &v);
        if self.s.opt.land {
            let near = View {
                camera: &cam,
                width: self.size.0,
                height: self.size.1,
                sun: sun.dir,
                half: scene.half,
                radius: scene.radius,
                low: low - 40.0,
                high,
                selected: -9.0,
                shadows: true,
                heat: false,
                chunks: &chunks,
                focus: self.focus(),
                reach: self.c.reach,
            };
            let gpu = &self.s.gpu;
            self.r.render(&near, Some(&|gl, p| unsafe { gpu.common(gl, p, &v) }));
        }
    }
}

/// 별 행렬을 세차와 그날의 회전으로 나눈다 (궤적은 그 사이에서 돌린다)
fn precession_of(now: &Sky) -> sky::Mat3 {
    let (s, e) = (now.star_matrix(), now.equator_matrix());
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| e[k][r] * s[k][c]).sum()))
}

#[wasm_bindgen]
impl Engine {
    // ---- 먼 지형 ----

    /// 수십 km 밖 산과 바다에 필요한 고도 타일
    pub fn far_tiles(&self) -> Result<String, JsError> {
        Ok(json!({ "z": FAR_ZOOM, "tiles": far_tiles(&self.scene()?.frame) }).to_string())
    }
    pub fn add_far(&mut self, x: u32, y: u32, png: &[u8]) -> Result<(), JsError> {
        self.s.far_tiles.insert((x, y), DemTile::from_png(png).map_err(err)?);
        Ok(())
    }
    pub fn build_far(&mut self) -> Result<(), JsError> {
        let far = FarTerrain::new(&self.scene()?.frame, &self.s.far_tiles);
        self.s.far_tiles.clear();
        self.s.gpu.set_far(&self.r, Some(&far.mesh())).map_err(err)?;
        self.s.far = Some(far);
        self.update_skyline();
        Ok(())
    }

    // ---- 보는 자리와 방향 ----

    pub fn set_sky_mode(&mut self, on: bool) {
        if on {
            // 지도에서 건물 층수를 바꿨을 수 있으니 같은 자리에 다시 선다
            let e = self.s.look.eye;
            self.stand(e[0], e[2]);
        }
        self.s.on = on;
        self.r.invalidate_shadow();
    }
    /// 걷기를 멈췄거나 둘레 지도가 늘었을 때: 가리는 것을 다시 살핀다
    pub fn settle(&mut self) -> Result<(), JsError> {
        self.update_skyline();
        self.update_sky()
    }
    /// 서는 자리(장면 좌표 m)를 옮긴다
    pub fn stand_at(&mut self, x: f64, z: f64) -> Result<(), JsError> {
        self.stand(x, z);
        self.update_sky()
    }
    /// 영역 안에서 꼭대기가 가장 높은 건물 옥상에 선다. 건물이 없으면 false
    pub fn stand_high(&mut self) -> Result<bool, JsError> {
        let best = self.scene()?.buildings.iter().max_by(|a, b| a.top.total_cmp(&b.top));
        let Some((x, z)) = best.map(|b| {
            let r = &b.rings[0];
            let n = r.len() as f64;
            let c = r.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
            // ㄷ자 건물처럼 무게중심이 밖이면 모서리에서 조금 들어간 곳을 찾는다
            let near = |p: &[f64; 2]| (0..8).map(move |k| (k as f64 * 0.785).sin_cos()).map(|(s, c)| [p[0] + s * 1.5, p[1] + c * 1.5]).find(|q| point_in_rings(*q, &b.rings));
            let p = if point_in_rings(c, &b.rings) { c } else { r.iter().find_map(near).unwrap_or(r[0]) };
            (p[0], p[1])
        }) else {
            return Ok(false);
        };
        self.stand(x, z);
        self.update_sky()?;
        Ok(true)
    }
    /// [x, z, 땅에서 눈까지의 높이, 해발]
    pub fn eye(&self) -> Result<Vec<f64>, JsError> {
        let e = self.s.look.eye;
        Ok(vec![e[0], e[2], e[1] - self.scene()?.terrain.height(e[0], e[2]), e[1]])
    }
    pub fn set_look(&mut self, yaw: f64, alt: f64, fov: f64) {
        self.s.yaw = yaw.rem_euclid(360.0);
        self.s.alt = alt.clamp(-45.0, 89.0);
        self.s.look.fov = fov.clamp(1.0, 100.0);
    }
    /// [방위, 고도, 시야각]
    pub fn look(&self) -> Vec<f64> {
        vec![self.s.yaw, self.s.alt, self.s.look.fov]
    }
    /// 화면 높이를 1로 본 만큼 하늘을 끈다
    pub fn drag_look(&mut self, dx: f64, dy: f64) {
        let mut c = self.cam;
        c.look = Some(self.s.look);
        let k = (2.0 * c.tan_half().atan()).to_degrees().min(110.0);
        let cos = self.s.alt.to_radians().cos().max(0.25);
        self.set_look(self.s.yaw - dx * k / cos, self.s.alt + dy * k, self.s.look.fov);
    }

    // ---- 시각과 하늘 ----

    pub fn set_sky_options(&mut self, json: &str) -> Result<(), JsError> {
        let land = self.s.opt.land;
        self.s.opt = serde_json::from_str(json).map_err(err)?;
        if land != self.s.opt.land {
            self.update_skyline();
        }
        self.update_sky()
    }

    /// 날짜와 시각(KST 분, 1440을 넘으면 다음 날)을 정한다. 돌려주는 값:
    /// [해 방위, 해 고도, 달 방위, 달 고도, 달의 밝은 비율, 이각, 보이는 등급, 해가 지형에 가림, 달이 지형에 가림, 궤적(분)]
    pub fn set_sky_time(&mut self, year: i32, month: u32, day: u32, minute: f64) -> Result<Vec<f64>, JsError> {
        self.date = Date { year, month, day };
        self.s.minute = minute;
        self.r.invalidate_shadow();
        self.update_sky()?;
        let now = self.s.now.unwrap();
        let (s, m) = (now.sun(), now.moon());
        self.sun = s.dir;
        let hid = |b: &sky::Body, r: f64| (b.alt + r < self.s.skyline.at(b.az)) as u8 as f64;
        Ok(vec![s.az, s.alt, m.az, m.alt, now.moon_lit(), now.elongation(), self.s.limit, hid(&s, sky::SUN_RADIUS), hid(&m, 0.0), self.s.trail])
    }

    /// 기준 날짜의 from~to분 사이에 일어나는 일과 그날 달의 모습
    pub fn sky_events(&self, from: f64, to: f64) -> Result<String, JsError> {
        let (lat, lon) = self.place()?;
        let e = sky::events(lat, lon, self.date, from, to);
        // 산과 건물 위로 실제로 처음 보이는 때, 마지막으로 보이는 때
        let over = |m: f64| {
            let b = Sky::new(lat, lon, Time::kst(self.date, m)).sun();
            b.alt + sky::SUN_RADIUS - self.s.skyline.at(b.az)
        };
        let seen = sky::crossings(from, to, 1.0, over);
        let at = |up: bool| {
            let c = if up { seen.iter().find(|c| c.1) } else { seen.iter().rev().find(|c| !c.1) };
            c.map(|c| {
                let b = Sky::new(lat, lon, Time::kst(self.date, c.0)).sun();
                json!({ "minute": c.0, "az": b.az, "alt": b.alt })
            })
        };
        let curve = |moon: bool| -> Vec<f64> {
            (0..=144)
                .map(|i| {
                    let s = Sky::new(lat, lon, Time::kst(self.date, from + (to - from) * i as f64 / 144.0));
                    ((if moon { s.moon().alt } else { s.sun().alt }) * 100.0).round() / 100.0
                })
                .collect()
        };
        Ok(json!({
            "events": e, "seen_rise": at(true), "seen_set": at(false),
            "sun": curve(false), "moon": curve(true), "from": from, "to": to, "lat": lat, "lon": lon,
        })
        .to_string())
    }

    /// 음력 한 달: 날마다 minute분의 달 모양
    pub fn moon_month(&self, minute: f64) -> Result<String, JsError> {
        let (lat, lon) = self.place()?;
        let first = engine_core::sun::julian_day(self.date) - (sky::lunar(self.date).day as f64 - 1.0);
        let mut out = Vec::new();
        for i in 0..30 {
            let (d, _) = sky::kst_date(first + i as f64);
            let l = sky::lunar(d);
            if i > 27 && l.day == 1 {
                break;
            }
            let s = Sky::new(lat, lon, Time::kst(d, minute));
            let (m, e) = (s.moon(), s.elongation());
            out.push(json!({
                "date": [d.year, d.month as i32, d.day as i32], "lunar": l, "elong": e, "lit": s.moon_lit(),
                "name": sky::phase_name(e), "az": m.az, "alt": m.alt, "dist": m.dist, "tilt": s.moon_tilt(),
            }));
        }
        Ok(json!(out).to_string())
    }

    /// 이름표 목록. 위치는 label_points가 같은 순서로 준다.
    pub fn sky_labels(&self) -> String {
        let mut v: Vec<_> = self.s.names.iter().map(|n| json!([n.name, n.kind])).collect();
        v.extend(sky::PLANETS.iter().map(|n| json!([n, "planet"])));
        v.extend([json!(["해", "sun"]), json!(["달", "moon"])]);
        v.extend(DIRS.iter().map(|n| json!([n, "dir"])));
        v.extend(self.s.marks.iter().map(|m| json!([m.0, "mark"])));
        json!(v).to_string()
    }
    /// (방위, 고도) 반복 → (화면 x, y, 앞에 있으면 1) 반복
    pub fn project_sky(&self, v: &[f64]) -> Vec<f32> {
        let f = self.onto_screen();
        v.chunks_exact(2).flat_map(|p| f(sky::dir(p[0], p[1]))).collect()
    }
    /// 이름표마다 (화면 x 0~1, y 0~1, 보이면 1)
    pub fn label_points(&self) -> Vec<f32> {
        let Some(now) = self.s.now else { return vec![] };
        let onto = self.onto_screen();
        let mut out = Vec::new();
        let mut put = |d: Vec3, show: bool| {
            let p = onto(d);
            out.extend([p[0], p[1], if show { p[2] } else { 0.0 }]);
        };
        let clear = |az: f64, alt: f64| alt > self.s.skyline.at(az);
        for n in &self.s.names {
            let (az, alt) = now.star(n.ra, n.dec);
            let alt = alt + sky::refraction(alt);
            let bright = match n.kind.as_str() {
                "con" => self.s.opt.constellations && self.s.limit > 2.0 + n.mag * 0.7,
                _ => self.s.limit > n.mag + 0.6,
            };
            put(sky::dir(az, alt), bright && clear(az, alt));
        }
        for i in 0..5 {
            let b = now.planet(i);
            put(b.dir, self.s.limit > b.mag + 0.3 && clear(b.az, b.alt));
        }
        for b in [now.sun(), now.moon()] {
            put(b.dir, clear(b.az, b.alt));
        }
        for i in 0..8 {
            let az = i as f64 * 45.0;
            put(sky::dir(az, self.s.skyline.at(az).clamp(0.0, 60.0)), true);
        }
        for (_, d) in &self.s.marks {
            put(*d, true);
        }
        out
    }
}
