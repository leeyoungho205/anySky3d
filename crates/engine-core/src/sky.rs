//! 해·달·행성·별의 위치, 뜨고 지는 시각, 달 모양, 음력.
//!
//! 해는 NOAA 식, 달은 Meeus 「Astronomical Algorithms」 47장, 행성은 JPL 근사 궤도 요소를 쓴다.
//! 방향 벡터는 장면과 같은 축을 쓴다: x = 동, y = 위, z = 남.

use crate::sun::{self, Date, KST_OFFSET_MIN};
use serde::Serialize;

pub type Vec3 = [f64; 3];
/// 행 우선 3×3
pub type Mat3 = [[f64; 3]; 3];

pub const SUN_RADIUS: f64 = 0.267;
const EARTH_RADIUS_KM: f64 = 6378.14;
const AU_KM: f64 = 149_597_870.7;

fn sind(d: f64) -> f64 {
    d.to_radians().sin()
}
fn cosd(d: f64) -> f64 {
    d.to_radians().cos()
}
pub fn apply(m: &Mat3, v: Vec3) -> Vec3 {
    m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}
fn mul3(a: &Mat3, b: &Mat3) -> Mat3 {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}
pub fn from_radec(ra: f64, dec: f64) -> Vec3 {
    [cosd(dec) * cosd(ra), cosd(dec) * sind(ra), sind(dec)]
}
/// 방위·고도(°) → 방향
pub fn dir(az: f64, alt: f64) -> Vec3 {
    [sind(az) * cosd(alt), sind(alt), -cosd(az) * cosd(alt)]
}
/// 방향 → 방위·고도(°)
pub fn azalt(v: Vec3) -> (f64, f64) {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (v[0].atan2(-v[2]).to_degrees().rem_euclid(360.0), (v[1] / l).clamp(-1.0, 1.0).asin().to_degrees())
}

/// 대기 굴절(°). 지평선 아래로 내려가면 부드럽게 0으로 줄인다.
pub fn refraction(alt: f64) -> f64 {
    let a = alt.max(-1.0);
    let r = 1.02 / (a + 10.3 / (a + 5.11)).to_radians().tan() / 60.0;
    if alt < -1.0 { r * (1.0 + (alt + 1.0) / 3.0).max(0.0) } else { r.max(0.0) }
}
pub fn refract(v: Vec3) -> Vec3 {
    let (az, alt) = azalt(v);
    dir(az, alt + refraction(alt))
}

/// 세계시와 역학시의 차이(초). 연도별 관측값을 잇는다.
fn delta_t(year: f64) -> f64 {
    const T: [(f64, f64); 7] =
        [(1900.0, -3.0), (1950.0, 29.0), (1970.0, 40.0), (1990.0, 57.0), (2000.0, 64.0), (2020.0, 69.4), (2060.0, 78.0)];
    let i = T.iter().rposition(|p| p.0 <= year).unwrap_or(0).min(T.len() - 2);
    let (a, b) = (T[i], T[i + 1]);
    a.1 + (b.1 - a.1) * ((year - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Time {
    /// 율리우스일(세계시)
    pub jd: f64,
}

impl Time {
    pub fn kst(d: Date, minute: f64) -> Self {
        Time { jd: sun::julian_day(d) + (minute - KST_OFFSET_MIN) / 1440.0 }
    }
    /// 역학시 기준 J2000부터의 율리우스 세기
    fn t(&self) -> f64 {
        let year = 2000.0 + (self.jd - 2_451_545.0) / 365.25;
        (self.jd + delta_t(year) / 86_400.0 - 2_451_545.0) / 36_525.0
    }
    /// 지방 항성시(°)
    fn lst(&self, lon: f64) -> f64 {
        let d = self.jd - 2_451_545.0;
        (280.46061837 + 360.985_647_366_29 * d + 0.000387933 * (d / 36525.0).powi(2) + lon).rem_euclid(360.0)
    }
}

/// KST 달력 날짜와 그날의 분
pub fn kst_date(jd: f64) -> (Date, f64) {
    let x = jd + 0.5 + KST_OFFSET_MIN / 1440.0;
    let z = x.floor();
    let a = ((z - 1_867_216.25) / 36_524.25).floor();
    let b = z + 1.0 + a - (a / 4.0).floor() + 1524.0;
    let c = ((b - 122.1) / 365.25).floor();
    let e = ((b - (365.25 * c).floor()) / 30.6001).floor();
    let day = b - (365.25 * c).floor() - (30.6001 * e).floor();
    let month = if e < 14.0 { e - 1.0 } else { e - 13.0 };
    let year = if month > 2.0 { c - 4716.0 } else { c - 4715.0 };
    (Date { year: year as i32, month: month as u32, day: day as u32 }, (x - z) * 1440.0)
}

fn obliquity(t: f64) -> f64 {
    23.4392911 - 0.0130042 * t + 0.00256 * cosd(125.04 - 1934.136 * t)
}
fn nutation_lon(t: f64) -> f64 {
    -0.00478 * sind(125.04 - 1934.136 * t)
}
/// 황도 좌표 → 그날의 적도 좌표 (단위 벡터)
fn ecl_to_eq(lambda: f64, beta: f64, eps: f64) -> Vec3 {
    let v = from_radec(lambda, beta);
    [v[0], v[1] * cosd(eps) - v[2] * sind(eps), v[1] * sind(eps) + v[2] * cosd(eps)]
}

/// 그날의 적도 좌표 → 땅에서 본 방향
fn local(lat: f64, lst: f64) -> Mat3 {
    let (s, c, sl, cl) = (sind(lst), cosd(lst), sind(lat), cosd(lat));
    [[-s, c, 0.0], [cl * c, cl * s, sl], [sl * c, sl * s, -cl]]
}

/// 세차: J2000 적도 좌표 → 그날의 적도 좌표
fn precession(t: f64) -> Mat3 {
    let s = |a: f64, b: f64, c: f64| (a + (b + c * t) * t) * t / 3600.0;
    let (z1, z2, th) = (s(2306.2181, 0.30188, 0.017998), s(2306.2181, 1.09468, 0.018203), s(2004.3109, -0.42665, -0.041833));
    let (cz, sz, ct, st, ce, se) = (cosd(z2), sind(z2), cosd(th), sind(th), cosd(z1), sind(z1));
    [
        [ce * ct * cz - se * sz, -se * ct * cz - ce * sz, -st * cz],
        [ce * ct * sz + se * cz, -se * ct * sz + ce * cz, -st * sz],
        [ce * st, -se * st, ct],
    ]
}

/// 해의 겉보기 황경(°)
pub fn sun_longitude(t: f64) -> f64 {
    sun::ecliptic(t).0
}

/// 달의 황경·황위(°)와 거리(km)
pub fn moon_ecliptic(t: f64) -> (f64, f64, f64) {
    let lp = 218.3164477 + t * (481_267.88123421 - 0.0015786 * t);
    let d = 297.8501921 + t * (445_267.1114034 - 0.0018819 * t);
    let m = 357.5291092 + t * 35_999.0502909;
    let mp = 134.9633964 + t * (477_198.8675055 + 0.0087414 * t);
    let f = 93.2720950 + t * (483_202.0175233 - 0.0036539 * t);
    let e = 1.0 - 0.002516 * t;
    let arg = |k: &[i32; 4]| k[0] as f64 * d + k[1] as f64 * m + k[2] as f64 * mp + k[3] as f64 * f;
    let ecc = |k: &[i32; 4]| e.powi(k[1].abs());
    let (mut l, mut r, mut b) = (0.0, 0.0, 0.0);
    for (k, sl, sr) in MOON_LR {
        l += *sl as f64 * ecc(k) * sind(arg(k));
        r += *sr as f64 * ecc(k) * cosd(arg(k));
    }
    for (k, sb) in MOON_B {
        b += *sb as f64 * ecc(k) * sind(arg(k));
    }
    let (a1, a2, a3) = (119.75 + 131.849 * t, 53.09 + 479_264.29 * t, 313.45 + 481_266.484 * t);
    l += 3958.0 * sind(a1) + 1962.0 * sind(lp - f) + 318.0 * sind(a2);
    b += -2235.0 * sind(lp) + 382.0 * sind(a3) + 175.0 * (sind(a1 - f) + sind(a1 + f)) + 127.0 * sind(lp - mp) - 115.0 * sind(lp + mp);
    ((lp + l / 1e6 + nutation_lon(t)).rem_euclid(360.0), b / 1e6, 385_000.56 + r / 1000.0)
}

/// 해와 달의 황경 차이(°): 0 삭, 90 상현, 180 망, 270 하현
pub fn elongation(t: f64) -> f64 {
    (moon_ecliptic(t).0 - sun_longitude(t)).rem_euclid(360.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// 땅에서 본 방향 (굴절 포함)
    pub dir: Vec3,
    pub az: f64,
    pub alt: f64,
    /// 굴절을 뺀 고도
    pub true_alt: f64,
    pub mag: f64,
    /// 지구 중심에서의 거리(km)
    pub dist: f64,
}

pub const PLANETS: [&str; 5] = ["수성", "금성", "화성", "목성", "토성"];

/// 한 장소, 한 순간의 하늘
#[derive(Clone, Copy, Debug)]
pub struct Sky {
    t: f64,
    lat: f64,
    /// 지방 항성시(°)
    pub lst: f64,
    to_local: Mat3,
}

impl Sky {
    pub fn new(lat: f64, lon: f64, time: Time) -> Self {
        let t = time.t();
        let lst = time.lst(lon) + nutation_lon(t) * cosd(obliquity(t));
        Sky { t, lat, lst: lst.rem_euclid(360.0), to_local: local(lat, lst) }
    }
    fn body(&self, eq: Vec3, dist: f64, mag: f64) -> Body {
        let mut v = apply(&self.to_local, eq);
        // 지표면에서 보는 만큼의 시차. 달은 거의 1°까지 낮아 보인다.
        let u = (0.99664719 * self.lat.to_radians().tan()).atan();
        let (up, north) = (0.99664719 * u.sin(), u.cos());
        let (sl, cl) = (sind(self.lat), cosd(self.lat));
        let o = EARTH_RADIUS_KM / dist;
        v[1] -= o * (up * sl + north * cl);
        v[2] -= o * (north * sl - up * cl);
        let (az, true_alt) = azalt(v);
        let alt = true_alt + refraction(true_alt);
        Body { dir: dir(az, alt), az, alt, true_alt, mag, dist }
    }
    pub fn sun(&self) -> Body {
        let (l, r) = sun::ecliptic(self.t);
        self.body(ecl_to_eq(l, 0.0, obliquity(self.t)), r * AU_KM, -26.7)
    }
    pub fn moon(&self) -> Body {
        let (l, b, d) = moon_ecliptic(self.t);
        self.body(ecl_to_eq(l, b, obliquity(self.t)), d, -12.7)
    }
    pub fn planet(&self, i: usize) -> Body {
        let t = self.t;
        let e = heliocentric(&ELEMENTS[2], t);
        let mut p = heliocentric(&ELEMENTS[[0, 1, 3, 4, 5][i]], t);
        let len = |v: Vec3| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let sub = |a: Vec3, b: Vec3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        // 빛이 오는 동안 움직인 만큼 되돌린다
        let lag = len(sub(p, e)) * 0.005_775_518 / 36_525.0;
        p = heliocentric(&ELEMENTS[[0, 1, 3, 4, 5][i]], t - lag);
        let g = sub(p, e);
        let (d, r, re) = (len(g), len(p), len(e));
        let phase = ((d * d + r * r - re * re) / (2.0 * d * r)).clamp(-1.0, 1.0).acos().to_degrees();
        let base = 5.0 * (r * d).log10();
        let mag = base
            + match i {
                0 => -0.42 + phase * (0.0380 - phase * (0.000273 - 0.000002 * phase)),
                1 => -4.40 + phase * (0.0009 + phase * (0.000239 - 0.00000065 * phase)),
                2 => -1.52 + 0.016 * phase,
                3 => -9.40 + 0.005 * phase,
                _ => -8.88 + 0.044 * phase,
            };
        let (c, s) = (cosd(23.43928), sind(23.43928));
        let eq = [g[0] / d, (g[1] * c - g[2] * s) / d, (g[1] * s + g[2] * c) / d];
        self.body(apply(&precession(t), eq), d * AU_KM, mag)
    }
    /// J2000 적도 좌표 → 땅에서 본 방향 (굴절 전). 별과 별자리에 쓴다.
    pub fn star_matrix(&self) -> Mat3 {
        mul3(&self.to_local, &precession(self.t))
    }
    /// 그날의 적도 좌표 → 땅에서 본 방향 (굴절 전)
    pub fn equator_matrix(&self) -> Mat3 {
        self.to_local
    }
    /// 땅에서 본 방향(굴절 전) → 그날의 적도 좌표
    pub fn to_equator(&self, v: Vec3) -> Vec3 {
        apply(&transpose(&self.to_local), v)
    }
    /// J2000 적도 좌표 → 그날의 적도 좌표
    pub fn of_date(&self, v: Vec3) -> Vec3 {
        apply(&precession(self.t), v)
    }
    pub fn star(&self, ra: f64, dec: f64) -> (f64, f64) {
        azalt(apply(&self.star_matrix(), from_radec(ra, dec)))
    }
    /// 황도 위의 점 (굴절 전)
    pub fn ecliptic_point(&self, lambda: f64) -> Vec3 {
        apply(&self.to_local, ecl_to_eq(lambda, 0.0, obliquity(self.t)))
    }
    /// 달의 북쪽(황도 북극 방향으로 어림)
    pub fn ecliptic_pole(&self) -> Vec3 {
        apply(&self.to_local, ecl_to_eq(0.0, 90.0, obliquity(self.t)))
    }
    pub fn elongation(&self) -> f64 {
        elongation(self.t)
    }
    /// 달이 빛나는 비율(0~1)
    pub fn moon_lit(&self) -> f64 {
        let (l, b, d) = moon_ecliptic(self.t);
        let (sl, r) = sun::ecliptic(self.t);
        let psi = (cosd(b) * cosd(l - sl)).acos();
        let i = (r * AU_KM * psi.sin()).atan2(d - r * AU_KM * psi.cos());
        (1.0 + i.cos()) / 2.0
    }
    /// 달의 밝은 쪽이 향하는 화면 각도(°): 0 위, 90 오른쪽
    pub fn moon_tilt(&self) -> f64 {
        use crate::camera::{cross, dot};
        let (m, l) = (self.moon().dir, self.moon_light());
        let right = crate::camera::norm(cross(m, [0.0, 1.0, 0.0]));
        dot(l, right).atan2(dot(l, cross(right, m))).to_degrees()
    }
    /// 달에서 해 쪽을 향하는 방향 (땅의 축)
    pub fn moon_light(&self) -> Vec3 {
        let (s, m) = (self.sun(), self.moon());
        let v: Vec3 = std::array::from_fn(|i| s.dir[i] * s.dist - m.dir[i] * m.dist);
        crate::camera::norm(v)
    }
}

/// 적위 dec인 천체가 하루 동안 지나는 길 (굴절 포함, 시간각 −180~180°)
pub fn diurnal_circle(lat: f64, dec: f64, n: usize) -> Vec<Vec3> {
    let m = local(lat, 0.0);
    (0..=n).map(|i| refract(apply(&m, from_radec(180.0 - i as f64 * 360.0 / n as f64, dec)))).collect()
}
pub fn transpose(m: &Mat3) -> Mat3 {
    std::array::from_fn(|r| std::array::from_fn(|c| m[c][r]))
}

/// 별 하나의 하루. 시각은 기준 날짜 0시부터의 분
#[derive(Clone, Copy, Debug, Serialize)]
pub struct StarDay {
    /// 가장 높은 때와 그 방위·고도
    pub top: Event,
    /// 지지 않는 별이면 둘 다 None
    pub rise: Option<Event>,
    pub set: Option<Event>,
    /// 하루 내내 지평선 위
    pub always: bool,
    /// 천구의 북극에서 떨어진 각도
    pub from_pole: f64,
}

/// eq(그날의 적도 좌표)의 별이 near분에 가장 가까이 남중하는 때와 그 앞뒤로 뜨고 지는 때. 아예 뜨지 않으면 None
pub fn star_day(lat: f64, lon: f64, date: Date, eq: Vec3, near: f64) -> Option<StarDay> {
    const TURN: f64 = 360.985_647_37 / 1440.0;
    let dec = eq[2].clamp(-1.0, 1.0).asin().to_degrees();
    let ra = eq[1].atan2(eq[0]).to_degrees();
    let h = (Sky::new(lat, lon, Time::kst(date, near)).lst - ra + 540.0).rem_euclid(360.0) - 180.0;
    let top = near - h / TURN;
    let at = |minute: f64| {
        let (az, alt) = azalt(apply(&local(lat, (minute - top) * TURN + ra), eq));
        Event { minute, az, alt: alt + refraction(alt) }
    };
    // 굴절 때문에 실제로는 지평선 조금 아래(-0.57°)에서 뜨고 진다
    let edge = -0.567;
    let c = (sind(edge) - sind(lat) * sind(dec)) / (cosd(lat) * cosd(dec));
    if c >= 1.0 {
        return None;
    }
    let always = c <= -1.0;
    let half = c.clamp(-1.0, 1.0).acos().to_degrees() / TURN;
    let some = |m: f64| (!always).then(|| at(m));
    Some(StarDay { top: at(top), rise: some(top - half), set: some(top + half), always, from_pole: 90.0 - dec })
}

pub fn sun_declination(time: Time) -> f64 {
    let t = time.t();
    ecl_to_eq(sun_longitude(t), 0.0, obliquity(t))[2].asin().to_degrees()
}

// ---- 뜨고 지는 시각 ----

/// f가 0을 지나는 시각들: (분, 올라가면 true)
pub fn crossings(from: f64, to: f64, step: f64, f: impl Fn(f64) -> f64) -> Vec<(f64, bool)> {
    let mut out = Vec::new();
    let (mut a, mut fa) = (from, f(from));
    while a < to {
        let b = (a + step).min(to);
        let fb = f(b);
        if (fa < 0.0) != (fb < 0.0) {
            let (mut lo, mut hi) = (a, b);
            for _ in 0..30 {
                let mid = (lo + hi) / 2.0;
                if (f(mid) < 0.0) == (fa < 0.0) { lo = mid } else { hi = mid }
            }
            out.push(((lo + hi) / 2.0, fb >= 0.0));
        }
        (a, fa) = (b, fb);
    }
    out
}

#[derive(Clone, Copy, Serialize, Debug, Default)]
pub struct Event {
    pub minute: f64,
    pub az: f64,
    pub alt: f64,
}

#[derive(Clone, Serialize, Debug, Default)]
pub struct DayEvents {
    pub sunrise: Option<Event>,
    pub sunset: Option<Event>,
    pub noon: Option<Event>,
    /// 해 중심이 −6°, −12°, −18°를 지나는 시각 (아침, 저녁)
    pub dawn: [Option<f64>; 3],
    pub dusk: [Option<f64>; 3],
    pub moonrise: Option<Event>,
    pub moonset: Option<Event>,
    pub moon_noon: Option<Event>,
}

/// 기준 날짜의 from~to분(KST) 사이 사건. 해는 윗가장자리, 달은 중심이 지평선에 닿는 때로 잰다.
pub fn events(lat: f64, lon: f64, date: Date, from: f64, to: f64) -> DayEvents {
    let sky = |m: f64| Sky::new(lat, lon, Time::kst(date, m));
    let ev = |m: f64, b: Body| Event { minute: m, az: b.az, alt: b.alt };
    let pick = |v: &[(f64, bool)], up: bool| v.iter().find(|c| c.1 == up).map(|c| c.0);
    let s = crossings(from, to, 10.0, |m| sky(m).sun().alt + SUN_RADIUS);
    let m = crossings(from, to, 10.0, |m| sky(m).moon().alt);
    // 남중: 방위가 남쪽(180°)을 지나는 때. 한국에서는 해와 달이 늘 천정의 남쪽으로 지난다.
    let sn = crossings(from, to, 10.0, |m| -sky(m).sun().dir[0]);
    let mn = crossings(from, to, 10.0, |m| -sky(m).moon().dir[0]);
    let south = |v: &[(f64, bool)], moon: bool| {
        v.iter().filter(|c| c.1).map(|c| ev(c.0, if moon { sky(c.0).moon() } else { sky(c.0).sun() })).find(|e| (e.az - 180.0).abs() < 90.0)
    };
    let tw = |a: f64, up: bool| pick(&crossings(from, to, 10.0, |m| sky(m).sun().true_alt + a), up);
    DayEvents {
        sunrise: pick(&s, true).map(|m| ev(m, sky(m).sun())),
        sunset: pick(&s, false).map(|m| ev(m, sky(m).sun())),
        noon: south(&sn, false),
        dawn: [6.0, 12.0, 18.0].map(|a| tw(a, true)),
        dusk: [6.0, 12.0, 18.0].map(|a| tw(a, false)),
        moonrise: pick(&m, true).map(|m| ev(m, sky(m).moon())),
        moonset: pick(&m, false).map(|m| ev(m, sky(m).moon())),
        moon_noon: south(&mn, true),
    }
}

// ---- 달 모양과 음력 ----

/// jd 앞뒤에서 이각이 target(°)이 되는 때. jd에 가장 가까운 것을 찾는다.
pub fn phase_near(jd: f64, target: f64) -> f64 {
    let mut j = jd;
    for i in 0..8 {
        let mut d = (target - elongation(Time { jd: j }.t())).rem_euclid(360.0);
        if d > 180.0 || (i > 0 && d > 180.0) {
            d -= 360.0;
        }
        j += d / 12.190_749;
    }
    j
}
/// jd 이전(같은 때 포함)의 마지막 삭
pub fn new_moon_before(jd: f64) -> f64 {
    let n = phase_near(jd, 0.0);
    if n > jd { phase_near(n - 29.53, 0.0) } else { n }
}

fn day_number(jd: f64) -> i64 {
    (jd + 0.5 + KST_OFFSET_MIN / 1440.0).floor() as i64
}
/// 해의 황경이 target(°)이 되는 때 (near 근처)
pub fn solar_term(near: f64, target: f64) -> f64 {
    let mut j = near;
    for _ in 0..6 {
        let mut d = (target - sun_longitude(Time { jd: j }.t())).rem_euclid(360.0);
        if d > 180.0 {
            d -= 360.0;
        }
        j += d / 0.985_647;
    }
    j
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Lunar {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub leap: bool,
}

/// 양력 → 음력. 삭이 든 날이 1일, 동지가 든 달이 11월, 중기가 없는 달이 윤달이다.
pub fn lunar(date: Date) -> Lunar {
    let end = sun::julian_day(date) + 1.0 - KST_OFFSET_MIN / 1440.0 - 1e-6;
    let today = day_number(end);
    let solstice = |y: i32| solar_term(sun::julian_day(Date { year: y, month: 12, day: 21 }), 270.0);
    let month_of = |jd: f64| {
        // jd가 든 날의 끝까지 본다
        let last = day_number(jd) as f64 + 0.5 - KST_OFFSET_MIN / 1440.0 - 1e-6;
        new_moon_before(last)
    };
    let mut y = date.year;
    let mut m11 = month_of(solstice(y));
    if day_number(m11) > today {
        y -= 1;
        m11 = month_of(solstice(y));
    }
    let next11 = month_of(solstice(y + 1));
    let count = ((next11 - m11) / 29.530_588).round() as usize;
    let starts: Vec<f64> = (0..=count).map(|i| phase_near(m11 + i as f64 * 29.530_588, 0.0)).collect();
    // 중기 번호: 황경을 30°로 나눈 몫. 달의 첫날 0시와 다음 달 첫날 0시 사이에 바뀌지 않으면 중기가 없다.
    let term = |jd: f64| {
        let midnight = day_number(jd) as f64 - 0.5 - KST_OFFSET_MIN / 1440.0;
        (sun_longitude(Time { jd: midnight }.t()) / 30.0).floor() as i32
    };
    let leap = (count == 13).then(|| (1..13).find(|&i| term(starts[i]) == term(starts[i + 1]))).flatten();
    let i = (0..count).rev().find(|&i| day_number(starts[i]) <= today).unwrap_or(0);
    let n = i - leap.is_some_and(|l| i >= l) as usize;
    let month = (10 + n as u32) % 12 + 1;
    Lunar {
        year: if n < 2 { y } else { y + 1 },
        month,
        day: (today - day_number(starts[i]) + 1) as u32,
        leap: leap == Some(i),
    }
}

/// 교과서에서 쓰는 달 이름
pub fn phase_name(elongation: f64) -> &'static str {
    match elongation {
        e if !(6.0..354.0).contains(&e) => "삭(보이지 않는 달)",
        e if e < 60.0 => "초승달",
        e if e < 82.0 => "차오르는 달",
        e if e < 98.0 => "상현달",
        e if e < 168.0 => "차오르는 달",
        e if e <= 192.0 => "보름달",
        e if e < 262.0 => "기우는 달",
        e if e <= 278.0 => "하현달",
        e if e < 300.0 => "기우는 달",
        _ => "그믐달",
    }
}

// ---- 표 ----

fn heliocentric(el: &[[f64; 6]; 2], t: f64) -> Vec3 {
    let v: [f64; 6] = std::array::from_fn(|i| el[0][i] + el[1][i] * t);
    let [a, e, i, l, peri, node] = v;
    let m = ((l - peri + 180.0).rem_euclid(360.0) - 180.0).to_radians();
    let mut ea = m + e * m.sin();
    for _ in 0..8 {
        ea -= (ea - e * ea.sin() - m) / (1.0 - e * ea.cos());
    }
    let (x, y) = (a * (ea.cos() - e), a * (1.0 - e * e).sqrt() * ea.sin());
    let w = peri - node;
    let (cw, sw, co, so, ci, si) = (cosd(w), sind(w), cosd(node), sind(node), cosd(i), sind(i));
    [
        (cw * co - sw * so * ci) * x + (-sw * co - cw * so * ci) * y,
        (cw * so + sw * co * ci) * x + (-sw * so + cw * co * ci) * y,
        sw * si * x + cw * si * y,
    ]
}

/// JPL 「Keplerian Elements for Approximate Positions of the Major Planets」 표 1 (1800~2050년)
const ELEMENTS: [[[f64; 6]; 2]; 6] = [
    [[0.38709927, 0.20563593, 7.00497902, 252.25032350, 77.45779628, 48.33076593], [0.00000037, 0.00001906, -0.00594749, 149472.67411175, 0.16047689, -0.12534081]],
    [[0.72333566, 0.00677672, 3.39467605, 181.97909950, 131.60246718, 76.67984255], [0.00000390, -0.00004107, -0.00078890, 58517.81538729, 0.00268329, -0.27769418]],
    [[1.00000261, 0.01671123, -0.00001531, 100.46457166, 102.93768193, 0.0], [0.00000562, -0.00004392, -0.01294668, 35999.37244981, 0.32327364, 0.0]],
    [[1.52371034, 0.09339410, 1.84969142, -4.55343205, -23.94362959, 49.55953891], [0.00001847, 0.00007882, -0.00813131, 19140.30268499, 0.44441088, -0.29257343]],
    [[5.20288700, 0.04838624, 1.30439695, 34.39644051, 14.72847983, 100.47390909], [-0.00011607, -0.00013253, -0.00183714, 3034.74612775, 0.21252668, 0.20469106]],
    [[9.53667594, 0.05386179, 2.48599187, 49.95424423, 92.59887831, 113.66242448], [-0.00125060, -0.00050991, 0.00193609, 1222.49362201, -0.41897216, -0.28867794]],
];

/// [D, M, M', F], 황경 계수(10⁻⁶°), 거리 계수(m)
#[rustfmt::skip]
const MOON_LR: &[([i32; 4], i32, i32)] = &[
    ([0,0,1,0],6288774,-20905355),([2,0,-1,0],1274027,-3699111),([2,0,0,0],658314,-2955968),([0,0,2,0],213618,-569925),
    ([0,1,0,0],-185116,48888),([0,0,0,2],-114332,-3149),([2,0,-2,0],58793,246158),([2,-1,-1,0],57066,-152138),
    ([2,0,1,0],53322,-170733),([2,-1,0,0],45758,-204586),([0,1,-1,0],-40923,-129620),([1,0,0,0],-34720,108743),
    ([0,1,1,0],-30383,104755),([2,0,0,-2],15327,10321),([0,0,1,2],-12528,0),([0,0,1,-2],10980,79661),
    ([4,0,-1,0],10675,-34782),([0,0,3,0],10034,-23210),([4,0,-2,0],8548,-21636),([2,1,-1,0],-7888,24208),
    ([2,1,0,0],-6766,30824),([1,0,-1,0],-5163,-8379),([1,1,0,0],4987,-16675),([2,-1,1,0],4036,-12831),
    ([2,0,2,0],3994,-10445),([4,0,0,0],3861,-11650),([2,0,-3,0],3665,14403),([0,1,-2,0],-2689,-7003),
    ([2,0,-1,2],-2602,0),([2,-1,-2,0],2390,10056),([1,0,1,0],-2348,6322),([2,-2,0,0],2236,-9884),
    ([0,1,2,0],-2120,5751),([0,2,0,0],-2069,0),([2,-2,-1,0],2048,-4950),([2,0,1,-2],-1773,4130),
    ([2,0,0,2],-1595,0),([4,-1,-1,0],1215,-3958),([0,0,2,2],-1110,0),([3,0,-1,0],-892,3258),
    ([2,1,1,0],-810,2616),([4,-1,-2,0],759,-1897),([0,2,-1,0],-713,-2117),([2,2,-1,0],-700,2354),
    ([2,1,-2,0],691,0),([2,-1,0,-2],596,0),([4,0,1,0],549,-1423),([0,0,4,0],537,-1117),
    ([4,-1,0,0],520,-1571),([1,0,-2,0],-487,-1739),
];
#[rustfmt::skip]
const MOON_B: &[([i32; 4], i32)] = &[
    ([0,0,0,1],5128122),([0,0,1,1],280602),([0,0,1,-1],277693),([2,0,0,-1],173237),([2,0,-1,1],55413),([2,0,-1,-1],46271),
    ([2,0,0,1],32573),([0,0,2,1],17198),([2,0,1,-1],9266),([0,0,2,-1],8822),([2,-1,0,-1],8216),([2,0,-2,-1],4324),
    ([2,0,1,1],4200),([2,1,0,-1],-3359),([2,-1,-1,1],2463),([2,-1,0,1],2211),([2,-1,-1,-1],2065),([0,1,-1,-1],-1870),
    ([4,0,-1,-1],1828),([0,1,0,1],-1794),([0,0,0,3],-1749),([0,1,-1,1],-1565),([1,0,0,1],-1491),([0,1,1,1],-1475),
    ([0,1,1,-1],-1410),([0,1,0,-1],-1344),([1,0,0,-1],-1335),([0,0,3,1],1107),([4,0,0,-1],1021),([4,0,-1,1],833),
];
