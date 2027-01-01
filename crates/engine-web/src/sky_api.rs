//! 하늘 보기: 한 자리에 서서 해·달·별을 보는 기능의 JS 창구.

use crate::render::View;
use crate::sky_render::{SkyRenderer, SkyView};
use crate::stream::EYE;
use crate::{err, Engine};
use engine_core::atmosphere::{limiting_magnitude, Atmosphere, SkyLight};
use engine_core::camera::{between, Camera, Look, NEAR};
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
    /// 해(sun)나 행성(planets)의 궤적 길이(시간)
    mover_trail: f64,
    movers: String,
    /// 궤적에 빛가루를 뿌린다
    dust: bool,
    /// 같은 시각의 하늘을 날마다 넘긴다. 궤적이 낮에 끊기지 않는다
    yearly: bool,
    /// 달을 몇 배로 크게 그릴지. 0이면 달이 없는 하늘
    moon: f64,
    /// 오늘, 동지, 춘·추분, 하지에 해가 지나는 길
    paths: bool,
    /// 천구의 적도와 황도
    circles: bool,
}
impl Default for Options {
    fn default() -> Self {
        Options { land: true, air: true, constellations: false, trail: 0.0, mover_trail: 0.0, movers: String::new(), dust: false, yearly: false, moon: 1.0, paths: false, circles: false }
    }
}

fn cos_between(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// 눌러서 고른 별이나 행성
struct Picked {
    /// 그날의 적도 좌표
    eq: Vec3,
    name: Option<String>,
    planet: Option<usize>,
    mag: f64,
    bv: f64,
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
    /// (J2000 방향, 등급, 색지수)
    stars: Vec<(Vec3, f64, f64)>,
    picked: Option<Picked>,
    /// 별을 고정하고 볼 때 카메라의 오른쪽·앞 방향 (그날의 적도 좌표)
    lock: Option<[Vec3; 2]>,
}

fn unpack(b: &[u8]) -> Vec3 {
    let v = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as f64;
    sky::from_radec(v(0) / 65536.0 * 360.0, v(2) / 65535.0 * 180.0 - 90.0)
}

impl SkyState {
    pub fn new(r: &crate::render::Renderer) -> Result<Self, String> {
        let list: Vec<(Vec3, f64, f64)> =
            STARS.chunks_exact(6).map(|b| (unpack(b), b[4] as f64 / 25.0 - 2.0, b[5] as f64 / 100.0 - 0.4)).collect();
        let stars: Vec<f32> =
            list.iter().flat_map(|(d, m, c)| [d[0] as f32, d[1] as f32, d[2] as f32, *m as f32, *c as f32]).collect();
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
            look: Look { eye: [0.0, EYE, 0.0], fov: 60.0, roll: 0.0, near: NEAR },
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
            stars: list,
            picked: None,
            lock: None,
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
        self.s.limit = if self.s.opt.air { limiting_magnitude(sun.true_alt, if self.s.opt.moon > 0.0 { now.moon_lit() } else { 0.0 }, moon.alt) } else { 6.0 };
        let max = self.s.opt.trail * 60.0;
        self.s.trail = if max <= 0.0 { 0.0 } else if self.s.opt.air && !self.s.opt.yearly { self.night_minutes(lat, lon, max) } else { max };
        let planets: Vec<f32> = (0..5)
            .flat_map(|i| {
                let b = now.planet(i);
                let d = sky::dir(b.az, b.true_alt);
                [d[0] as f32, d[1] as f32, d[2] as f32, b.mag as f32, [0.9, 0.6, 1.5, 0.8, 1.0][i]]
            })
            .collect();
        self.s.gpu.set_planets(&self.r, &planets);
        let mut movers: Vec<f32> = Vec::new();
        let mut add = |b: &sky::Body, mag: f64, bv: f32| {
            let e = now.to_equator(sky::dir(b.az, b.true_alt));
            movers.extend([e[0] as f32, e[1] as f32, e[2] as f32, mag as f32, bv]);
        };
        match self.s.opt.movers.as_str() {
            "sun" => add(&sun, -2.0, 1.1),
            "planets" => (0..5).for_each(|i| {
                let b = now.planet(i);
                if b.mag < self.s.limit {
                    add(&b, b.mag, [0.9, 0.6, 1.5, 0.8, 1.0][i]);
                }
            }),
            _ => {}
        }
        self.s.gpu.set_movers(&self.r, &movers);
        if let Some(Picked { eq, planet: Some(i), .. }) = &mut self.s.picked {
            let b = now.planet(*i);
            *eq = now.to_equator(sky::dir(b.az, b.true_alt));
        }
        if let Some([r, f]) = self.s.lock {
            // 별을 고정하면 하늘이 돈 만큼 카메라가 따라 돈다
            let m = now.equator_matrix();
            let (yaw, alt, roll) = Camera::from_axes(sky::apply(&m, r), sky::apply(&m, f));
            (self.s.yaw, self.s.alt, self.s.look.roll) = (yaw, alt, roll);
        }
        self.s.now = Some(now);
        self.update_paths(lat);
        Ok(())
    }
    /// 고른 별의 하루. 보고 있는 밤의 한가운데(자정)에 가까운 남중을 고른다
    fn star_day(&self, p: &Picked) -> Option<sky::StarDay> {
        let (lat, lon) = self.place().ok()?;
        sky::star_day(lat, lon, self.date, p.eq, 1440.0)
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
        if let Some(p) = &self.s.picked {
            let dec = p.eq[2].clamp(-1.0, 1.0).asin().to_degrees();
            add(&sky::diurnal_circle(lat, dec, 360), [1.0, 0.82, 0.30, 0.9], false);
            if let Some(d) = self.star_day(p) {
                let clock = |m: f64| format!("{:02}:{:02}", (m.round() as i64).rem_euclid(1440) / 60, (m.round() as i64).rem_euclid(60));
                let mut mark = |name: &str, e: &sky::Event| self.s.marks.push((format!("{name} {}", clock(e.minute)), sky::dir(e.az, e.alt)));
                mark("가장 높이", &d.top);
                if let (Some(a), Some(b)) = (&d.rise, &d.set) {
                    mark("뜸", a);
                    mark("짐", b);
                }
            }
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

    /// 지금 화면을 그리는 지도 쪽 카메라. 지도와 하늘 사이를 나는 중이면 그 사이 어딘가다
    pub(crate) fn map_camera(&self) -> Camera {
        let Some((s, rise)) = self.flight else { return self.cam };
        let mut c = between(&self.cam, &self.sky_camera(), s, rise);
        if let (Some(l), true) = (&mut c.look, s < 1.0) {
            // 언덕을 넘을 때 땅속으로 들어가지 않는다
            if let Some(g) = self.ground_at(l.eye[0], l.eye[2]) {
                l.eye[1] = l.eye[1].max(g + EYE);
            }
        }
        c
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
            moonlight: if self.s.opt.moon <= 0.0 { 0.0 } else { (lit.powi(2) * moon.alt.to_radians().sin().max(0.0).sqrt()) as f32 },
            light: &self.s.light,
            air: self.s.opt.air as u8 as f32,
            limit: self.s.limit as f32,
            precession: precession_of(&now),
            equator: now.equator_matrix(),
            trail: (self.s.trail / 1436.07 * std::f64::consts::TAU) as f32,
            mover_trail: (self.s.opt.mover_trail * 60.0 / 1436.07 * std::f64::consts::TAU) as f32,
            dust: self.s.opt.dust,
            grid: (now.lst / 360.0 * 1200.0) as f32,
            clock: (self.s.minute * 0.35 % 3600.0) as f32,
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

    // ---- 지도와 하늘 사이를 날기 ----

    /// s: 0 지도를 보던 자리, 1 땅에 선 자리. 눈에서 서는 자리까지의 거리(m)를 돌려준다.
    /// 나는 동안에는 하늘 대신 지도를 보던 때의 햇빛으로 땅을 보여 준다.
    pub fn fly(&mut self, s: f64) -> f64 {
        let rise = match self.flight {
            Some(f) => f.1,
            None => {
                self.r.invalidate_shadow();
                self.clear_rise()
            }
        };
        self.flight = Some((s.clamp(0.0, 1.0), rise));
        let (a, b) = (self.map_camera().eye(), self.s.look.eye);
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
    }
    /// 다 왔다. 이제부터 지도나 하늘을 평소처럼 그린다
    pub fn land(&mut self) {
        self.flight = None;
        self.r.invalidate_shadow();
    }
    /// 선 자리 뒤쪽으로 건물에 막히지 않고 내려올 수 있는 가장 완만한 각도(°)
    fn clear_rise(&self) -> f64 {
        let Some(s) = &self.scene else { return 32.0 };
        let y = self.s.yaw.to_radians();
        (0..7).map(|i| 32.0 + 9.0 * i as f64).find(|p| {
            let (sin, cos) = p.to_radians().sin_cos();
            !s.occluded(self.s.look.eye, [-y.sin() * cos, sin, y.cos() * cos])
        }).unwrap_or(86.0)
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
        let low = if self.s.lock.is_some() { -89.0 } else { -45.0 };
        self.s.alt = alt.clamp(low, 89.0);
        self.s.look.fov = fov.clamp(1.0, 100.0);
        if self.s.lock.is_some() {
            self.hold();
        }
    }
    /// 별을 고정하고 본다. 시간이 흐르면 하늘 대신 땅이 돈다
    pub fn lock_stars(&mut self, on: bool) {
        self.s.look.roll = 0.0;
        self.s.lock = None;
        if on {
            self.hold();
        } else {
            self.s.alt = self.s.alt.clamp(-45.0, 89.0);
        }
    }
    fn hold(&mut self) {
        let (r, _, f) = self.sky_camera().axes();
        self.s.lock = self.s.now.map(|n| [n.to_equator(r), n.to_equator(f)]);
    }

    // ---- 별 고르기 ----

    /// 화면 위치(0~1)에서 reach(화면 높이 비율) 안에 있는 별이나 행성을 고른다. 없으면 고른 것을 푼다.
    pub fn pick_star(&mut self, u: f64, v: f64, reach: f64) -> bool {
        self.s.picked = None;
        let Some(now) = self.s.now else { return false };
        let onto = self.onto_screen();
        // 가까운 것을 먼저 보되 밝은 별을 조금 우대한다
        let score = |d: Vec3, mag: f64| {
            let p = onto(d);
            let (az, alt) = sky::azalt(d);
            let r = ((p[0] as f64 - u) * self.cam.aspect).hypot(p[1] as f64 - v);
            (p[2] > 0.0 && r < reach && mag < self.s.limit && alt > self.s.skyline.at(az)).then_some(r + reach * 0.12 * mag)
        };
        let m = now.star_matrix();
        let stars = self.s.stars.iter().enumerate().filter_map(|(i, s)| Some((score(sky::refract(sky::apply(&m, s.0)), s.1)?, i, false)));
        let planets = (0..5).filter_map(|i| {
            let b = now.planet(i);
            Some((score(b.dir, b.mag)?, i, true))
        });
        let best = stars.chain(planets).min_by(|a, b| a.0.total_cmp(&b.0));
        self.s.picked = best.map(|(_, i, planet)| if planet { self.planet_of(&now, i) } else { self.star_of(&now, i) });
        self.s.picked.is_some()
    }
    fn planet_of(&self, now: &Sky, i: usize) -> Picked {
        let b = now.planet(i);
        Picked { eq: now.to_equator(sky::dir(b.az, b.true_alt)), name: Some(sky::PLANETS[i].into()), planet: Some(i), mag: b.mag, bv: 0.0 }
    }
    fn star_of(&self, now: &Sky, i: usize) -> Picked {
        let (d, mag, bv) = self.s.stars[i];
        let near = |n: &&Name| n.kind == "star" && cos_between(sky::from_radec(n.ra, n.dec), d) > 0.999_99;
        Picked { eq: now.of_date(d), name: self.s.names.iter().find(near).map(|n| n.name.clone()), planet: None, mag, bv }
    }
    /// 이름난 별이나 행성을 이름으로 고른다. 지평선 아래에 있어도 된다
    pub fn pick_named(&mut self, name: &str) -> bool {
        let Some(now) = self.s.now else { return false };
        self.s.picked = if let Some(i) = sky::PLANETS.iter().position(|p| *p == name) {
            Some(self.planet_of(&now, i))
        } else {
            self.s.names.iter().find(|n| n.kind == "star" && n.name == name).and_then(|n| {
                let q = sky::from_radec(n.ra, n.dec);
                let i = self.s.stars.iter().enumerate().max_by(|a, b| cos_between(a.1 .0, q).total_cmp(&cos_between(b.1 .0, q)))?.0;
                Some(self.star_of(&now, i))
            })
        };
        self.s.picked.is_some()
    }
    pub fn clear_star(&mut self) {
        self.s.picked = None;
    }
    /// 고른 별의 정보. 없으면 빈 문자열
    pub fn star_report(&self) -> Result<String, JsError> {
        let (Some(p), Some(now)) = (&self.s.picked, self.s.now) else { return Ok(String::new()) };
        let (az, alt) = sky::azalt(sky::refract(sky::apply(&now.equator_matrix(), p.eq)));
        // 색지수로 어림한 표면 온도 (Ballesteros 식)
        let temp = 4600.0 * (1.0 / (0.92 * p.bv + 1.7) + 1.0 / (0.92 * p.bv + 0.62));
        Ok(json!({
            "name": p.name, "planet": p.planet.is_some(), "mag": p.mag, "bv": p.bv, "temp": temp, "az": az, "alt": alt,
            "hour": (now.lst - p.eq[1].atan2(p.eq[0]).to_degrees()).rem_euclid(360.0), "dec": p.eq[2].clamp(-1.0, 1.0).asin().to_degrees(),
            "day": self.star_day(p),
        })
        .to_string())
    }
    /// 고른 별의 화면 위치 [x, y, 보이면 1]
    pub fn star_point(&self) -> Vec<f32> {
        let (Some(p), Some(now)) = (&self.s.picked, self.s.now) else { return vec![] };
        let d = sky::refract(sky::apply(&now.equator_matrix(), p.eq));
        let (az, alt) = sky::azalt(d);
        let q = self.onto_screen()(d);
        vec![q[0], q[1], if alt > self.s.skyline.at(az) { q[2] } else { 0.0 }]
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
        if self.s.lock.is_some() {
            // 기울어진 화면에서도 손가락을 따라가도록 화면의 축을 기준으로 돌린다
            let (r, u, f) = self.sky_camera().axes();
            let (a, b) = ((-dx * k).to_radians(), (dy * k).to_radians());
            let norm = engine_core::camera::norm;
            let f2 = norm(std::array::from_fn(|i| f[i] + r[i] * a.tan() + u[i] * b.tan()));
            let along = f2[0] * r[0] + f2[1] * r[1] + f2[2] * r[2];
            let r2 = norm(std::array::from_fn(|i| r[i] - f2[i] * along));
            let (yaw, alt, roll) = Camera::from_axes(r2, f2);
            (self.s.yaw, self.s.alt, self.s.look.roll) = (yaw, alt, roll);
            self.hold();
            return;
        }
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
        for (b, shown) in [(now.sun(), true), (now.moon(), self.s.opt.moon > 0.0)] {
            put(b.dir, shown && clear(b.az, b.alt));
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
