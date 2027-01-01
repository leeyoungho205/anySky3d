//! 하늘 색. 공기 분자(레일리), 먼지(미), 오존을 넣은 산란 계산으로 작은 표를 만든다.
//! 구름과 날씨는 넣지 않는다: 늘 맑은 하늘이다.

pub type Rgb = [f32; 3];
const RG: f32 = 6360.0;
const RT: f32 = 6460.0;
const RAYLEIGH: Rgb = [5.802e-3, 13.558e-3, 33.1e-3];
const MIE_S: f32 = 3.996e-3;
const MIE_E: f32 = 4.44e-3;
const OZONE: Rgb = [0.650e-3, 1.881e-3, 0.085e-3];
const G: f32 = 0.8;

/// 표의 크기: 가로 = 해에서 떨어진 방위(0~180°), 세로 = 고도(0~90°)
pub const W: usize = 48;
pub const H: usize = 40;
const TH: usize = 32;
const TM: usize = 160;

pub struct Atmosphere {
    trans: Vec<Rgb>,
}

/// 한 순간의 하늘 색과 빛
pub struct SkyLight {
    pub lut: Vec<Rgb>,
    /// 땅을 비추는 하늘빛, 햇빛, 지평선 부근의 색 (화면 밝기로 맞춘 값)
    pub ambient: Rgb,
    pub sun: Rgb,
    pub haze: Rgb,
}

fn density(h: f32) -> [f32; 3] {
    [(-h / 8.0).exp(), (-h / 1.2).exp(), (1.0 - (h - 25.0).abs() / 15.0).max(0.0)]
}
fn extinction(d: [f32; 3]) -> Rgb {
    std::array::from_fn(|c| RAYLEIGH[c] * d[0] + MIE_E * d[1] + OZONE[c] * d[2])
}
/// 반지름 r에서 천정각 코사인 mu로 나가 대기 끝에 닿는 거리
fn exit(r: f32, mu: f32) -> f32 {
    -r * mu + (r * r * (mu * mu - 1.0) + RT * RT).max(0.0).sqrt()
}
fn hits_ground(r: f32, mu: f32) -> bool {
    mu < 0.0 && r * r * (mu * mu - 1.0) + RG * RG > 0.0
}

impl Default for Atmosphere {
    fn default() -> Self {
        let mut trans = Vec::with_capacity(TH * TM);
        for i in 0..TH {
            let r = RG + 0.01 + 100.0 * (i as f32 / (TH - 1) as f32).powi(2);
            for j in 0..TM {
                let mu = Self::mu(j as f32 / (TM - 1) as f32);
                if hits_ground(r, mu) && mu < -0.05 - ((r - RG) * 2.0 / RG).max(0.0).sqrt() {
                    trans.push([0.0; 3]);
                    continue;
                }
                let (len, n) = (exit(r, mu), 60);
                let mut tau = [0.0f32; 3];
                let mut low = f32::MAX;
                for k in 0..n {
                    let t = (k as f32 + 0.5) / n as f32 * len;
                    let h = (r * r + t * t + 2.0 * r * mu * t).sqrt() - RG;
                    low = low.min(h);
                    let e = extinction(density(h.max(0.0)));
                    for c in 0..3 {
                        tau[c] += e[c] * len / n as f32;
                    }
                }
                // 땅에 가리는 경계를 부드럽게
                let cut = (1.0 + low / 1.5).clamp(0.0, 1.0);
                trans.push(tau.map(|t| (-t).exp() * cut));
            }
        }
        Atmosphere { trans }
    }
}

impl Atmosphere {
    /// 지평선 부근을 촘촘하게: x=0.5가 수평
    fn mu(x: f32) -> f32 {
        let s = 2.0 * x - 1.0;
        s * s.abs()
    }
    fn transmit(&self, r: f32, mu: f32) -> Rgb {
        let y = (((r - RG) / 100.0).clamp(0.0, 1.0)).sqrt() * (TH - 1) as f32;
        let x = (mu.signum() * mu.abs().sqrt() * 0.5 + 0.5).clamp(0.0, 1.0) * (TM - 1) as f32;
        let (i, j) = ((y as usize).min(TH - 2), (x as usize).min(TM - 2));
        let (v, u) = (y - i as f32, x - j as f32);
        let g = |i: usize, j: usize| self.trans[i * TM + j];
        std::array::from_fn(|c| {
            (g(i, j)[c] * (1.0 - u) + g(i, j + 1)[c] * u) * (1.0 - v) + (g(i + 1, j)[c] * (1.0 - u) + g(i + 1, j + 1)[c] * u) * v
        })
    }
    /// 땅에서 고도 alt(°)의 천체 빛이 대기를 지나며 남는 비율
    pub fn extinction_at(&self, alt: f64) -> Rgb {
        self.transmit(RG + 0.02, (alt.max(-1.0) as f32).to_radians().sin())
    }

    fn radiance(&self, sun_mu: f32, sun_sin: f32, alt: f32, rel: f32) -> Rgb {
        let r0 = RG + 0.05;
        let (mu, c) = (alt.sin(), alt.cos());
        // 해는 x-y 평면에 둔다
        let dir = [c * rel.cos(), mu];
        let cos_s = dir[0] * sun_sin + dir[1] * sun_mu;
        let pr = 3.0 / (16.0 * std::f32::consts::PI) * (1.0 + cos_s * cos_s);
        let g2 = G * G;
        let pm = 3.0 / (8.0 * std::f32::consts::PI) * (1.0 - g2) * (1.0 + cos_s * cos_s)
            / ((2.0 + g2) * (1.0 + g2 - 2.0 * G * cos_s).powf(1.5));
        let len = exit(r0, mu);
        const N: usize = 32;
        let (mut out, mut t_view, mut prev) = ([0.0f32; 3], [1.0f32; 3], 0.0f32);
        for k in 0..N {
            let end = len * ((k + 1) as f32 / N as f32).powi(2);
            let (dt, t) = (end - prev, (end + prev) / 2.0);
            prev = end;
            let (x, y) = (dir[0] * t, r0 + dir[1] * t);
            let side = c * rel.sin() * t;
            let r = (x * x + y * y + side * side).sqrt();
            let d = density((r - RG).max(0.0));
            let e = extinction(d);
            let smu = (x * sun_sin + y * sun_mu) / r;
            let ts = self.transmit(r, smu);
            // 여러 번 튄 빛은 조금 위의 공기에서 고르게 온다고 어림한다
            let tm = self.transmit((r + 12.0).min(RT), smu);
            for c in 0..3 {
                let (sr, sm) = (RAYLEIGH[c] * d[0], MIE_S * d[1]);
                let src = ts[c] * (sr * pr + sm * pm) + 0.045 * tm[c] * (sr + sm);
                let att = (-e[c] * dt).exp();
                out[c] += t_view[c] * src * (1.0 - att) / e[c].max(1e-9);
                t_view[c] *= att;
            }
        }
        out
    }

    /// 표의 칸 → (고도, 방위 차) 라디안
    pub fn cell(i: usize, j: usize) -> (f32, f32) {
        let (v, u) = (j as f32 / (H - 1) as f32, i as f32 / (W - 1) as f32);
        ((90.0 * v * v).to_radians(), (180.0 * u.powf(1.5)).to_radians())
    }

    /// 해 고도(°)에 맞는 하늘. 눈이 어둠에 적응하듯 밝기를 맞춘다.
    pub fn light(&self, sun_alt: f64) -> SkyLight {
        let a = (sun_alt as f32).to_radians();
        let mut lut = vec![[0.0f32; 3]; W * H];
        let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
        for j in 0..H {
            for i in 0..W {
                let (alt, rel) = Self::cell(i, j);
                let c = self.radiance(a.sin(), a.cos(), alt, rel);
                lut[j * W + i] = c;
                let w = alt.cos() * (j as f32 + 0.5) * (i as f32 + 1.0).sqrt();
                weight += w;
                for k in 0..3 {
                    sum[k] += c[k] * w;
                }
            }
        }
        let mean = sum.map(|s| s / weight);
        let lum = mean[0] * 0.21 + mean[1] * 0.72 + mean[2] * 0.07;
        let gain = display_level(sun_alt) / lum.max(1e-9);
        for c in &mut lut {
            *c = c.map(|v| v * gain);
        }
        let n = lut[..W].iter().fold([0.0f32; 3], |s, c| std::array::from_fn(|k| s[k] + c[k] / W as f32));
        let t = self.extinction_at(sun_alt + 0.3);
        let up = ((sun_alt + 0.8) / 1.5).clamp(0.0, 1.0) as f32;
        SkyLight { lut, ambient: mean.map(|v| v * gain), sun: t.map(|v| v.powf(0.7) * 2.6 * up), haze: n }
    }
}

/// 해 고도에 따른 화면 밝기 목표
fn display_level(alt: f64) -> f32 {
    const P: [(f64, f64); 8] =
        [(-18.0, 0.0), (-14.0, 0.006), (-10.0, 0.03), (-6.0, 0.075), (-3.0, 0.12), (0.0, 0.17), (6.0, 0.30), (20.0, 0.46)];
    lerp(&P, alt) as f32
}

/// 해 고도와 달빛에 따라 맨눈에 보이는 가장 어두운 별의 등급
pub fn limiting_magnitude(sun_alt: f64, moon_lit: f64, moon_alt: f64) -> f64 {
    const P: [(f64, f64); 7] = [(-18.0, 6.0), (-15.0, 5.5), (-12.0, 4.3), (-9.0, 2.6), (-6.0, 0.6), (-3.0, -1.8), (0.0, -4.0)];
    let moon = if moon_alt > 0.0 { 1.8 * moon_lit.powi(2) * moon_alt.to_radians().sin().sqrt() } else { 0.0 };
    lerp(&P, sun_alt) - moon * ((-sun_alt - 6.0) / 6.0).clamp(0.0, 1.0)
}

fn lerp(p: &[(f64, f64)], x: f64) -> f64 {
    if x <= p[0].0 {
        return p[0].1;
    }
    for w in p.windows(2) {
        if x <= w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0);
        }
    }
    p[p.len() - 1].1
}

/// 달 앞면 밝기 그림 (정사각형, 북쪽이 위). 바다와 큰 구덩이의 실제 위치로 단순하게 그린다.
pub fn moon_face(n: usize) -> Vec<u8> {
    /// (경도, 위도, 반지름, 밝기 변화)
    const SPOTS: &[(f32, f32, f32, f32)] = &[
        (-16.0, 33.0, 18.0, -0.36), (18.0, 28.0, 11.0, -0.38), (31.0, 8.0, 13.0, -0.40), (59.0, 17.0, 7.5, -0.40), (51.0, -8.0, 11.0, -0.34),
        (35.0, -15.0, 6.0, -0.34), (-17.0, -21.0, 11.0, -0.30), (-39.0, -24.0, 7.0, -0.38), (-57.0, 20.0, 19.0, -0.36), (-45.0, 2.0, 14.0, -0.34),
        (3.5, 13.0, 4.5, -0.28), (-23.0, -10.0, 7.5, -0.28), (-31.0, 7.0, 8.0, -0.24), (-25.0, 57.0, 6.0, -0.26), (-5.0, 57.0, 6.0, -0.26),
        (15.0, 57.0, 6.0, -0.24), (32.0, 54.0, 5.0, -0.2), (-11.0, -43.0, 4.0, 0.22), (-11.0, -43.0, 15.0, 0.07), (-20.0, 9.6, 3.0, 0.24),
        (-38.0, 8.0, 2.2, 0.2), (-47.5, 23.7, 2.0, 0.28), (-9.0, 51.6, 2.2, -0.2), (-68.0, -5.0, 3.5, -0.22),
    ];
    let wave = |x: f32, y: f32| ((x * 9.1 + y * 3.7).sin() + (y * 11.3 - x * 5.9).sin() + (x * 23.0 + y * 17.0).sin() * 0.5) / 2.5;
    let mut out = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            let (x, y) = ((i as f32 + 0.5) / n as f32 * 2.0 - 1.0, 1.0 - (j as f32 + 0.5) / n as f32 * 2.0);
            let z = (1.0 - x * x - y * y).max(0.0).sqrt();
            let w = wave(x, y);
            let mut v = 0.86 + 0.03 * wave(x * 3.0 + 1.0, y * 3.0);
            let mut sea = 0.0f32;
            for &(lon, lat, r, d) in SPOTS {
                let (o, a) = (lon.to_radians(), lat.to_radians());
                let cos = x * o.sin() * a.cos() + y * a.sin() + z * o.cos() * a.cos();
                let q = cos.clamp(-1.0, 1.0).acos().to_degrees() / (r * (1.0 + 0.16 * w));
                let k = 1.0 - ((q - 0.72) / 0.5).clamp(0.0, 1.0);
                let k = k * k * (3.0 - 2.0 * k);
                if d < 0.0 { sea = sea.min(d * k) } else { v += d * k }
            }
            out.push(((v + sea).clamp(0.0, 1.0) * 255.0) as u8);
        }
    }
    out
}
