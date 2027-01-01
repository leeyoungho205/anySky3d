//! 궤도 카메라와 4×4 행렬 (열 우선).

pub type Mat4 = [f32; 16];

pub fn mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

pub fn to_f32(m: &[f64; 16]) -> Mat4 {
    m.map(|v| v as f32)
}

pub fn norm(v: [f64; 3]) -> [f64; 3] {
    let l = dot(v, v).sqrt().max(1e-12);
    [v[0] / l, v[1] / l, v[2] / l]
}
pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// 오른쪽·위·뒤 축과 눈 위치로 만드는 보기 행렬
pub fn view(r: [f64; 3], u: [f64; 3], b: [f64; 3], eye: [f64; 3]) -> [f64; 16] {
    [
        r[0], u[0], b[0], 0.0, r[1], u[1], b[1], 0.0, r[2], u[2], b[2], 0.0,
        -dot(r, eye), -dot(u, eye), -dot(b, eye), 1.0,
    ]
}

/// 땅에 서서 하늘을 보는 눈
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub eye: [f64; 3],
    /// 화면 짧은 쪽의 시야각(°)
    pub fov: f64,
    /// 화면이 기울어진 각도(°). 별을 고정하고 볼 때만 0이 아니다
    pub roll: f64,
    /// 그리기 시작하는 거리(m). 땅에 서면 NEAR, 날아오를 때는 멀어진다
    pub near: f64,
}
pub const NEAR: f64 = 0.3;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// 있으면 궤도 대신 이 자리에서 본다. 이때 pitch는 올려다보는 각도의 음수다.
    pub look: Option<Look>,
    pub target: [f64; 3],
    /// 바라보는 방위(°, 북 0, 동 90)
    pub yaw: f64,
    /// 내려다보는 각도(°, 90 = 바로 위)
    pub pitch: f64,
    pub dist: f64,
    pub aspect: f64,
}

const FOV: f64 = 35.0;

impl Camera {
    /// (오른쪽, 위, 앞)
    pub fn axes(&self) -> ([f64; 3], [f64; 3], [f64; 3]) {
        let (y, p) = (self.yaw.to_radians(), self.pitch.to_radians());
        let forward = [y.sin() * p.cos(), -p.sin(), -y.cos() * p.cos()];
        let right = [y.cos(), 0.0, y.sin()];
        let up = cross(right, forward);
        let roll = self.look.map_or(0.0, |l| l.roll);
        if roll == 0.0 {
            return (right, up, forward);
        }
        let (s, c) = roll.to_radians().sin_cos();
        let mix = |a: f64, b: f64| std::array::from_fn(|i| right[i] * a + up[i] * b);
        (mix(c, s), mix(-s, c), forward)
    }

    /// 세 축 → (방위, 고도, 기울기). axes의 반대
    pub fn from_axes(right: [f64; 3], forward: [f64; 3]) -> (f64, f64, f64) {
        let yaw = forward[0].atan2(-forward[2]);
        let level = [yaw.cos(), 0.0, yaw.sin()];
        let roll = dot(right, cross(level, forward)).atan2(dot(right, level));
        (yaw.to_degrees().rem_euclid(360.0), forward[1].clamp(-1.0, 1.0).asin().to_degrees(), roll.to_degrees())
    }

    pub fn eye(&self) -> [f64; 3] {
        if let Some(l) = &self.look {
            return l.eye;
        }
        let f = self.axes().2;
        std::array::from_fn(|i| self.target[i] - f[i] * self.dist)
    }

    /// 세로 화면에서는 가로 폭에 맞춰 시야를 넓힌다
    pub fn tan_half(&self) -> f64 {
        if let Some(l) = &self.look {
            let short = (l.fov / 2.0).to_radians().tan();
            // 긴 쪽이 너무 넓어져 그림이 늘어나지 않게 한다
            let long = (short * self.aspect.max(1.0 / self.aspect)).min(2.1);
            return if self.aspect < 1.0 { long } else { long / self.aspect };
        }
        let t = (FOV / 2.0).to_radians().tan();
        if self.aspect < 1.0 { t / self.aspect.max(0.35).sqrt() } else { t }
    }

    pub fn view_proj(&self, scene_size: f64) -> [f64; 16] {
        if let Some(l) = &self.look {
            return self.view_proj_range(l.near, scene_size * 4.0 + (l.near - NEAR) * 50.0);
        }
        self.view_proj_range((self.dist * 0.02).max(0.5), self.dist + scene_size * 4.0)
    }

    pub fn view_proj_range(&self, near: f64, far: f64) -> [f64; 16] {
        let (r, u, f) = self.axes();
        let v = view(r, u, f.map(|c| -c), self.eye());
        let t = 1.0 / self.tan_half();
        let mut p = [0.0; 16];
        p[0] = t / self.aspect;
        p[5] = t;
        p[10] = (far + near) / (near - far);
        p[11] = -1.0;
        p[14] = 2.0 * far * near / (near - far);
        mul(&p, &v)
    }

    /// 화면 위치(−1~1, 위가 +) → 광선 방향
    pub fn ray(&self, nx: f64, ny: f64) -> [f64; 3] {
        let (r, u, f) = self.axes();
        let t = self.tan_half();
        norm(std::array::from_fn(|i| f[i] + r[i] * nx * t * self.aspect + u[i] * ny * t))
    }

    pub fn orbit(&mut self, dyaw: f64, dpitch: f64) {
        self.yaw = (self.yaw + dyaw).rem_euclid(360.0);
        self.pitch = (self.pitch + dpitch).clamp(8.0, 90.0);
    }

    /// 화면 높이를 1로 본 이동량만큼 땅을 끈다
    pub fn pan(&mut self, dx: f64, dy: f64) {
        let y = self.yaw.to_radians();
        let k = 2.0 * self.tan_half() * self.dist;
        let (sx, sy) = (dx * k, dy * k / self.pitch.to_radians().sin().max(0.35));
        self.target[0] += -y.cos() * sx + y.sin() * sy;
        self.target[2] -= y.sin() * sx + y.cos() * sy;
    }

    pub fn zoom(&mut self, factor: f64, max: f64) {
        self.dist = (self.dist * factor).clamp(40.0, max);
    }
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 지도와 하늘 사이를 나는 카메라. s가 0이면 지도를 보던 그대로, 1이면 땅에 선 눈 그대로다.
/// 서는 자리를 바라보며 내려앉고, 다 와서 고개를 든다. rise는 마지막에 내려오는 각도(°).
pub fn between(map: &Camera, sky: &Camera, s: f64, rise: f64) -> Camera {
    let Some(stand) = sky.look else { return *map };
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let turn = (sky.yaw - map.yaw + 540.0).rem_euclid(360.0) - 180.0;
    let (yaw, low) = (map.yaw + turn * smooth(0.0, 0.75, s), mix(map.pitch, rise, smooth(0.0, 0.6, s)));
    // 멀 때는 빠르게, 가까워질수록 천천히 다가간다
    const SOFT: f64 = 80.0;
    let dist = SOFT * ((1.0 + map.dist / SOFT).powf(1.0 - smooth(0.0, 1.0, s)) - 1.0);
    let c: [f64; 3] = std::array::from_fn(|i| mix(map.target[i], stand.eye[i], smooth(0.0, 0.55, s)));
    let at = Camera { look: None, target: c, yaw, pitch: low, dist, aspect: map.aspect };
    let tan = (mix(map.tan_half().ln(), sky.tan_half().ln(), smooth(0.25, 1.0, s))).exp();
    let short = if map.aspect < 1.0 { tan * map.aspect } else { tan };
    Camera {
        look: Some(Look {
            eye: at.eye(),
            fov: 2.0 * short.atan().to_degrees(),
            roll: stand.roll * smooth(0.6, 1.0, s),
            near: (dist * 0.02).max(NEAR),
        }),
        pitch: mix(low, sky.pitch, smooth(0.55, 1.0, s)),
        ..at
    }
}

/// 공 모양 범위가 화면에 걸칠 수 있는가 (vp는 열 우선)
pub fn in_view(vp: &[f64; 16], c: [f64; 3], r: f64) -> bool {
    let row = |i: usize| [vp[i], vp[4 + i], vp[8 + i], vp[12 + i]];
    let w = row(3);
    [0, 1].iter().flat_map(|&a| [(a, 1.0), (a, -1.0)]).all(|(a, s)| {
        let k = row(a);
        let p: [f64; 4] = std::array::from_fn(|i| w[i] + s * k[i]);
        let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        p[0] * c[0] + p[1] * c[1] + p[2] * c[2] + p[3] > -r * l
    })
}

/// 태양에서 내려다본 직교 투영. 장면 전체(모서리 8개)를 꼭 맞게 담는다.
/// center는 담을 영역의 가운데.
pub fn light_matrix(sun: [f64; 3], center: [f64; 2], half: f64, low: f64, high: f64) -> [f64; 16] {
    let up = if sun[1].abs() > 0.99 { [0.0, 0.0, -1.0] } else { [0.0, 1.0, 0.0] };
    let r = norm(cross(up, sun));
    let u = cross(sun, r);
    let v = view(r, u, sun, [0.0; 3]);
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for x in [center[0] - half, center[0] + half] {
        for y in [low, high] {
            for z in [center[1] - half, center[1] + half] {
                for (a, axis) in [r, u, sun].iter().enumerate() {
                    let d = dot(*axis, [x, y, z]);
                    lo[a] = lo[a].min(d);
                    hi[a] = hi[a].max(d);
                }
            }
        }
    }
    let mut p = [0.0; 16];
    for a in 0..3 {
        let (l, h) = (lo[a] - 1.0, hi[a] + 1.0);
        let s = if a == 2 { -1.0 } else { 1.0 };
        p[a * 5] = s * 2.0 / (h - l);
        p[12 + a] = -s * (h + l) / (h - l);
    }
    p[15] = 1.0;
    mul(&p, &v)
}
