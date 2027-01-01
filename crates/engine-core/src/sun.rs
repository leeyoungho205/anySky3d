//! 태양 위치 (NOAA 태양 계산식). 한국 표준시(UTC+9) 기준 날짜와 분을 받는다.

pub const KST_OFFSET_MIN: f64 = 9.0 * 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct SunPos {
    /// 북쪽 0°, 동쪽 90°
    pub azimuth: f64,
    /// 지평선 위 각도(°). 대기 굴절 포함
    pub elevation: f64,
}

impl SunPos {
    /// 태양을 향하는 단위 벡터 (x 동, y 위, z 남)
    pub fn dir(&self) -> [f64; 3] {
        let (a, e) = (self.azimuth.to_radians(), self.elevation.to_radians());
        [a.sin() * e.cos(), e.sin(), -a.cos() * e.cos()]
    }
}

/// 율리우스일 (그날 0시 UTC)
pub fn julian_day(d: Date) -> f64 {
    let (y, m) = if d.month <= 2 { (d.year - 1, d.month + 12) } else { (d.year, d.month) };
    let a = (y as f64 / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * (y as f64 + 4716.0)).floor() + (30.6001 * (m as f64 + 1.0)).floor() + d.day as f64 + b - 1524.5
}

/// 해의 겉보기 황경(°)과 거리(천문단위). t는 J2000부터의 율리우스 세기.
pub fn ecliptic(t: f64) -> (f64, f64) {
    let l0 = 280.46646 + t * (36_000.76983 + t * 0.0003032);
    let m = (357.52911 + t * (35_999.05029 - 0.0001537 * t)).to_radians();
    let ecc = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
    let c = m.sin() * (1.914602 - t * (0.004817 + 0.000014 * t))
        + (2.0 * m).sin() * (0.019993 - 0.000101 * t)
        + (3.0 * m).sin() * 0.000289;
    let r = 1.000001018 * (1.0 - ecc * ecc) / (1.0 + ecc * (m + c.to_radians()).cos());
    ((l0 + c - 0.00569 - 0.00478 * (125.04 - 1934.136 * t).to_radians().sin()).rem_euclid(360.0), r)
}

pub fn position(lat: f64, lon: f64, date: Date, minute_kst: f64) -> SunPos {
    let minute_utc = minute_kst - KST_OFFSET_MIN;
    let t = (julian_day(date) + minute_utc / 1440.0 - 2_451_545.0) / 36_525.0;

    let l0 = (280.46646 + t * (36_000.76983 + t * 0.0003032)).rem_euclid(360.0);
    let m = (357.52911 + t * (35_999.05029 - 0.0001537 * t)).to_radians();
    let ecc = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
    let c = m.sin() * (1.914602 - t * (0.004817 + 0.000014 * t))
        + (2.0 * m).sin() * (0.019993 - 0.000101 * t)
        + (3.0 * m).sin() * 0.000289;
    let omega = (125.04 - 1934.136 * t).to_radians();
    let lambda = (l0 + c - 0.00569 - 0.00478 * omega.sin()).to_radians();
    let eps0 = 23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60.0) / 60.0;
    let eps = (eps0 + 0.00256 * omega.cos()).to_radians();
    let decl = (eps.sin() * lambda.sin()).asin();

    let y = (eps / 2.0).tan().powi(2);
    let l0r = l0.to_radians();
    let eq_time = 4.0
        * (y * (2.0 * l0r).sin() - 2.0 * ecc * m.sin() + 4.0 * ecc * y * m.sin() * (2.0 * l0r).cos()
            - 0.5 * y * y * (4.0 * l0r).sin()
            - 1.25 * ecc * ecc * (2.0 * m).sin())
        .to_degrees();

    let solar_min = (minute_utc + eq_time + 4.0 * lon).rem_euclid(1440.0);
    let ha = (solar_min / 4.0 - 180.0).to_radians();
    let phi = lat.to_radians();
    let sin_el = phi.sin() * decl.sin() + phi.cos() * decl.cos() * ha.cos();
    let el = sin_el.clamp(-1.0, 1.0).asin();
    let az = ha.sin().atan2(ha.cos() * phi.sin() - decl.tan() * phi.cos()).to_degrees() + 180.0;

    let el_deg = el.to_degrees();
    let refraction = if el_deg > 85.0 {
        0.0
    } else if el_deg > 5.0 {
        let te = el.tan();
        (58.1 / te - 0.07 / te.powi(3) + 0.000086 / te.powi(5)) / 3600.0
    } else if el_deg > -0.575 {
        (1735.0 + el_deg * (-518.2 + el_deg * (103.4 + el_deg * (-12.79 + el_deg * 0.711)))) / 3600.0
    } else {
        -20.772 / el.tan() / 3600.0
    };
    SunPos { azimuth: az.rem_euclid(360.0), elevation: el_deg + refraction }
}

/// 일출·일몰 시각(KST 분). 해가 뜨지 않거나 지지 않는 날은 None.
pub fn rise_set(lat: f64, lon: f64, date: Date) -> Option<(f64, f64)> {
    // 굴절을 이미 더했으므로 태양 반지름(0.267°)만큼만 아래를 기준으로 삼는다.
    let f = |m: f64| position(lat, lon, date, m).elevation + 0.267;
    let noon = (0..1440).step_by(10).map(|m| m as f64).max_by(|a, b| f(*a).total_cmp(&f(*b)))?;
    let bisect = |mut lo: f64, mut hi: f64| {
        if f(lo) > 0.0 || f(hi) < 0.0 {
            return None;
        }
        for _ in 0..40 {
            let mid = (lo + hi) / 2.0;
            if f(mid) > 0.0 { hi = mid } else { lo = mid }
        }
        Some((lo + hi) / 2.0)
    };
    Some((bisect(noon - 720.0, noon)?, bisect(noon + 720.0, noon)?))
}
