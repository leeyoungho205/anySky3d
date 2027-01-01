//! 하늘 보기 렌더러: 대기 → 별과 선 → 달 → 먼 산과 바다.

use crate::render::{program, texture, GpuMesh, Renderer, Res};
use crate::sky_shaders::*;
use engine_core::atmosphere::{self, SkyLight};
use engine_core::camera::{to_f32, Camera};
use engine_core::sky::{Mat3, Vec3};
use glow::HasContext;

struct Buf {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    count: i32,
}

pub struct SkyRenderer {
    sky: glow::Program,
    star: glow::Program,
    trail: glow::Program,
    dust: glow::Program,
    line: glow::Program,
    moon: glow::Program,
    far: glow::Program,
    lut: glow::Texture,
    face: glow::Texture,
    empty: glow::VertexArray,
    stars: Buf,
    trails: Buf,
    planets: Buf,
    /// 행성과 해·달의 궤적용 (그날의 적도 좌표)
    movers: Buf,
    constellations: Buf,
    paths: Buf,
    far_mesh: Option<GpuMesh>,
}

/// 그릴 때 바뀌는 값들
pub struct SkyView<'a> {
    pub camera: &'a Camera,
    pub width: i32,
    pub height: i32,
    /// CSS 픽셀 하나의 실제 픽셀 수
    pub px: f32,
    pub sun: Vec3,
    pub moon: Vec3,
    pub moon_pole: Vec3,
    pub moon_light: Vec3,
    /// 달 반지름(라디안)
    pub moon_radius: f64,
    pub moon_tint: [f32; 3],
    pub moonlight: f32,
    pub light: &'a SkyLight,
    /// 1이면 대기 있음, 0이면 대기를 걷어낸 하늘
    pub air: f32,
    pub limit: f32,
    pub precession: Mat3,
    pub equator: Mat3,
    /// 궤적 길이(라디안)
    pub trail: f32,
    /// movers의 궤적 길이(라디안)
    pub mover_trail: f32,
    /// 궤적에 빛가루를 뿌린다
    pub dust: bool,
    /// 지방 항성시를 1200칸으로 나눈 값
    pub grid: f32,
    /// 반짝임에 쓰는 시각(초)
    pub clock: f32,
    pub constellations: bool,
    pub land: bool,
    /// 먼 지형의 가운데가 장면 원점에서 떨어진 만큼
    pub far_off: [f32; 2],
    pub near: f32,
}

const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const SEGMENTS: i32 = 96;
/// 빛가루를 뿌릴 밝은 별의 수
const DUSTY: i32 = 240;
pub const NIGHT: [f32; 3] = [0.0019, 0.0034, 0.0092];

fn bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}
unsafe fn set3(gl: &glow::Context, p: glow::Program, name: &str, v: [f32; 3]) {
    gl.uniform_3_f32(gl.get_uniform_location(p, name).as_ref(), v[0], v[1], v[2]);
}
unsafe fn set1(gl: &glow::Context, p: glow::Program, name: &str, v: f32) {
    gl.uniform_1_f32(gl.get_uniform_location(p, name).as_ref(), v);
}
unsafe fn mat3(gl: &glow::Context, p: glow::Program, name: &str, m: &Mat3) {
    let v: [f32; 9] = std::array::from_fn(|i| m[i % 3][i / 3] as f32);
    gl.uniform_matrix_3_f32_slice(gl.get_uniform_location(p, name).as_ref(), false, &v);
}
fn f3(v: Vec3) -> [f32; 3] {
    v.map(|x| x as f32)
}

impl SkyRenderer {
    /// stars: (x, y, z, 등급, 색지수) 반복. lines: (점 a, 점 b) 반복. 모두 J2000 적도 좌표.
    pub fn new(r: &Renderer, stars: &[f32], lines: &[f32]) -> Res<Self> {
        let gl = &r.gl;
        // SAFETY: render.rs와 같다.
        unsafe {
            let make = |vs: &[&str], fs: &[&str]| program(gl, &[&[HEAD], vs].concat().concat(), &[&[HEAD], fs].concat().concat());
            let lut = texture(gl, glow::LINEAR)?;
            let face = texture(gl, glow::LINEAR_MIPMAP_LINEAR)?;
            let n = 256;
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, n, n, 0, glow::RED, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&atmosphere::moon_face(n as usize))));
            gl.generate_mipmap(glow::TEXTURE_2D);
            let star_vs = ["uniform float uAir;\n", REFRACT, STAR_VS];
            let bufs = |div: u32| -> Res<Buf> { buffer(gl, &[(3, 0), (2, 12)], 20, div) };
            let seg = || buffer(gl, &[(3, 0), (3, 12), (4, 24)], 40, 1);
            let s = SkyRenderer {
                sky: make(&[SKY_VS], &[COMMON, SKY_FS])?,
                star: make(&star_vs, &[STAR_FS])?,
                trail: make(&[REFRACT, TRAIL_VS], &[TRAIL_FS])?,
                dust: make(&[REFRACT, DUST_VS], &[STAR_FS])?,
                line: make(&[REFRACT, LINE_VS], &[LINE_FS])?,
                moon: make(&["uniform vec3 uMoon;\n", MOON_VS], &[COMMON, MOON_FS])?,
                far: make(&[FAR_VS], &[COMMON, SURFACE, FAR_FS])?,
                lut,
                face,
                empty: gl.create_vertex_array()?,
                stars: bufs(0)?,
                trails: bufs(1)?,
                planets: bufs(0)?,
                movers: bufs(1)?,
                constellations: seg()?,
                paths: seg()?,
                far_mesh: None,
            };
            fill(gl, &s.stars, stars);
            fill(gl, &s.trails, stars);
            let col = [0.45f32, 0.62, 0.95, 0.5];
            let seg: Vec<f32> = lines.chunks_exact(6).flat_map(|l| l.iter().copied().chain(col)).collect();
            fill(gl, &s.constellations, &seg);
            Ok(SkyRenderer {
                stars: Buf { count: stars.len() as i32 / 5, ..s.stars },
                trails: Buf { count: stars.len() as i32 / 5, ..s.trails },
                constellations: Buf { count: seg.len() as i32 / 10, ..s.constellations },
                ..s
            })
        }
    }

    pub fn set_far(&mut self, r: &Renderer, m: Option<&engine_core::mesh::Mesh>) -> Res<()> {
        let old = self.far_mesh.take();
        self.far_mesh = m.map(|m| r.upload(old, m)).transpose()?;
        Ok(())
    }
    pub fn set_planets(&mut self, r: &Renderer, v: &[f32]) {
        unsafe { fill(&r.gl, &self.planets, v) };
        self.planets.count = v.len() as i32 / 5;
    }
    /// (그날의 적도 좌표 x, y, z, 등급, 색지수) 반복
    pub fn set_movers(&mut self, r: &Renderer, v: &[f32]) {
        unsafe { fill(&r.gl, &self.movers, v) };
        self.movers.count = v.len() as i32 / 5;
    }
    /// (점 a, 점 b, 색 rgba) 반복
    pub fn set_paths(&mut self, r: &Renderer, v: &[f32]) {
        unsafe { fill(&r.gl, &self.paths, v) };
        self.paths.count = v.len() as i32 / 10;
    }
    pub fn set_light(&self, r: &Renderer, l: &SkyLight) {
        let data: Vec<f32> = l.lut.iter().flatten().copied().collect();
        unsafe {
            r.gl.bind_texture(glow::TEXTURE_2D, Some(self.lut));
            r.gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB16F as i32, atmosphere::W as i32, atmosphere::H as i32, 0, glow::RGB, glow::FLOAT, glow::PixelUnpackData::Slice(Some(&bytes(&data))));
        }
    }

    /// 여러 셰이더가 함께 쓰는 값
    pub unsafe fn common(&self, gl: &glow::Context, p: glow::Program, v: &SkyView) {
        gl.use_program(Some(p));
        gl.active_texture(glow::TEXTURE3);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.lut));
        gl.uniform_1_i32(gl.get_uniform_location(p, "uLut").as_ref(), 3);
        set3(gl, p, "uSun", f3(v.sun));
        set3(gl, p, "uMoon", f3(v.moon));
        set3(gl, p, "uSunT", if v.air > 0.5 { v.light.sun } else if v.sun[1] > -0.005 { [2.2; 3] } else { [0.0; 3] });
        set3(gl, p, "uNight", NIGHT);
        set3(gl, p, "uAmb", v.light.ambient);
        set3(gl, p, "uHaze", v.light.haze);
        set3(gl, p, "uEye", f3(v.camera.eye()));
        set1(gl, p, "uAir", v.air);
        set1(gl, p, "uMoonlight", v.moonlight);
    }

    pub fn render(&self, r: &Renderer, v: &SkyView) {
        let gl = &r.gl;
        let (right, up, fwd) = v.camera.axes();
        // 방향만 쓰므로 가까운·먼 거리는 아무 값이나 좋다
        let vp = to_f32(&v.camera.view_proj_range(0.3, 1000.0));
        let size = [v.width as f32 / 2.0, v.height as f32 / 2.0];
        unsafe {
            gl.viewport(0, 0, v.width, v.height);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.depth_mask(false);

            let p = self.sky;
            self.common(gl, p, v);
            let t = v.camera.tan_half();
            gl.uniform_2_f32(gl.get_uniform_location(p, "uTan").as_ref(), (t * v.camera.aspect) as f32, t as f32);
            set3(gl, p, "uRight", f3(right));
            set3(gl, p, "uUp", f3(up));
            set3(gl, p, "uFwd", f3(fwd));
            let g = |i: usize| (v.light.ambient[i] + v.light.sun[i] * (v.sun[1].max(0.0) as f32) * 0.8 + NIGHT[i] * 3.0) * [0.13, 0.15, 0.10][i];
            set3(gl, p, "uGroundC", std::array::from_fn(g));
            gl.bind_vertex_array(Some(self.empty));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);

            gl.enable(glow::BLEND);
            let mats = |p: glow::Program, a: &Mat3, b: &Mat3| {
                gl.use_program(Some(p));
                gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(p, "uVP").as_ref(), false, &vp);
                gl.uniform_2_f32(gl.get_uniform_location(p, "uView").as_ref(), size[0], size[1]);
                mat3(gl, p, "uPre", a);
                mat3(gl, p, "uEq", b);
                set1(gl, p, "uPx", v.px);
                set1(gl, p, "uAir", v.air);
                set1(gl, p, "uLimit", v.limit);
            };

            // 선: 별자리, 해가 지나는 길 등
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ZERO, glow::ONE);
            let p = self.line;
            if v.constellations && v.limit > 2.0 {
                mats(p, &v.precession, &v.equator);
                set1(gl, p, "uWidth", 0.9 * v.px);
                set1(gl, p, "uTrim", 0.012);
                gl.uniform_1_i32(gl.get_uniform_location(p, "uBend").as_ref(), 1);
                gl.bind_vertex_array(Some(self.constellations.vao));
                gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, self.constellations.count);
            }
            if self.paths.count > 0 {
                mats(p, &IDENTITY, &IDENTITY);
                set1(gl, p, "uWidth", 1.3 * v.px);
                set1(gl, p, "uTrim", 0.0);
                gl.uniform_1_i32(gl.get_uniform_location(p, "uBend").as_ref(), 0);
                gl.bind_vertex_array(Some(self.paths.vao));
                gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, self.paths.count);
            }

            // 별과 행성: 빛을 더한다
            gl.blend_func_separate(glow::ONE, glow::ONE, glow::ZERO, glow::ONE);
            let leave = |b: &Buf, pre: &Mat3, trail: f32, limit: f32| {
                if trail < 0.001 || b.count == 0 {
                    return;
                }
                gl.bind_vertex_array(Some(b.vao));
                let p = self.trail;
                mats(p, pre, &v.equator);
                set1(gl, p, "uTrail", trail);
                set1(gl, p, "uLimit", limit);
                set1(gl, p, "uDim", if v.dust { 0.6 } else { 1.0 });
                gl.uniform_1_i32(gl.get_uniform_location(p, "uSeg").as_ref(), SEGMENTS);
                gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, SEGMENTS * 2 + 2, b.count.min(1100));
                if v.dust {
                    let p = self.dust;
                    mats(p, pre, &v.equator);
                    set1(gl, p, "uTrail", trail);
                    set1(gl, p, "uLimit", limit);
                    set1(gl, p, "uGrid", v.grid);
                    set1(gl, p, "uClock", v.clock);
                    let n = (trail / std::f32::consts::TAU * 1200.0).ceil().min(1200.0) as i32;
                    gl.draw_arrays_instanced(glow::POINTS, 0, n, b.count.min(DUSTY));
                }
            };
            leave(&self.movers, &IDENTITY, v.mover_trail, v.limit.max(4.6));
            if v.limit > -4.0 {
                leave(&self.trails, &v.precession, v.trail, v.limit.min(4.6));
                mats(self.star, &v.precession, &v.equator);
                gl.bind_vertex_array(Some(self.stars.vao));
                gl.draw_arrays(glow::POINTS, 0, self.stars.count);
                mats(self.star, &IDENTITY, &IDENTITY);
                gl.bind_vertex_array(Some(self.planets.vao));
                gl.draw_arrays(glow::POINTS, 0, self.planets.count);
            }

            // 달
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ZERO, glow::ONE);
            use engine_core::camera::{cross, dot, norm};
            let m = v.moon;
            let k = dot(v.moon_pole, m);
            let u = norm(std::array::from_fn(|i| v.moon_pole[i] - m[i] * k));
            let rt = norm(cross(m, u));
            let p = self.moon;
            self.common(gl, p, v);
            gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(p, "uVP").as_ref(), false, &vp);
            set3(gl, p, "uR", f3(rt.map(|x| x * v.moon_radius)));
            set3(gl, p, "uU", f3(u.map(|x| x * v.moon_radius)));
            let l = v.moon_light;
            set3(gl, p, "uLight", f3([dot(l, rt), dot(l, u), -dot(l, m)]));
            set3(gl, p, "uMoonT", v.moon_tint);
            set1(gl, p, "uShine", if v.air > 0.5 && v.sun[1] > 0.0 { 0.55 } else { 1.5 });
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.face));
            gl.uniform_1_i32(gl.get_uniform_location(p, "uFace").as_ref(), 0);
            gl.bind_vertex_array(Some(self.empty));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

            gl.disable(glow::BLEND);
            gl.depth_mask(true);
            gl.enable(glow::DEPTH_TEST);
            if let (true, Some(m)) = (v.land, &self.far_mesh) {
                let p = self.far;
                self.common(gl, p, v);
                let vp = to_f32(&v.camera.view_proj_range(150.0, 60_000.0));
                gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(p, "uVP").as_ref(), false, &vp);
                gl.uniform_2_f32(gl.get_uniform_location(p, "uOff").as_ref(), v.far_off[0], v.far_off[1]);
                set1(gl, p, "uNear", v.near);
                gl.bind_vertex_array(Some(m.vao));
                gl.draw_elements(glow::TRIANGLES, m.count, glow::UNSIGNED_INT, 0);
                // 가까운 땅은 늘 먼 땅 앞에 있다
                gl.clear(glow::DEPTH_BUFFER_BIT);
            }
            gl.enable(glow::CULL_FACE);
            gl.active_texture(glow::TEXTURE0);
        }
    }
}

unsafe fn buffer(gl: &glow::Context, attrs: &[(i32, i32)], stride: i32, divisor: u32) -> Res<Buf> {
    let vao = gl.create_vertex_array()?;
    gl.bind_vertex_array(Some(vao));
    let vbo = gl.create_buffer()?;
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    for (i, (n, off)) in attrs.iter().enumerate() {
        gl.enable_vertex_attrib_array(i as u32);
        gl.vertex_attrib_pointer_f32(i as u32, *n, glow::FLOAT, false, stride, *off);
        gl.vertex_attrib_divisor(i as u32, divisor);
    }
    gl.bind_vertex_array(None);
    Ok(Buf { vao, vbo, count: 0 })
}
unsafe fn fill(gl: &glow::Context, b: &Buf, v: &[f32]) {
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(b.vbo));
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes(v), glow::STATIC_DRAW);
}
