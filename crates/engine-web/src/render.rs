//! WebGL2 렌더러: 태양에서 본 깊이 그림 → 본 화면.

use crate::shaders::*;
use crate::sky_shaders::{COMMON, HEAD, SURFACE};
use engine_core::camera::{in_view, light_matrix, to_f32, Camera};
use engine_core::mesh::Mesh;
use glow::HasContext;

pub struct GpuMesh {
    pub vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    pub count: i32,
}

/// 태양에서 본 깊이 그림
struct Shadow {
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    size: i32,
    dirty: bool,
    light: [f32; 16],
    texel: f32,
    center: [f64; 2],
    half: f64,
}

/// 지면 그림의 상태
#[derive(Clone, Copy, Default)]
pub struct Paint {
    /// 위성사진인가
    pub photo: bool,
    /// 한 변의 픽셀 수
    pub px: f32,
}

/// 둘레 지도 조각 하나
pub struct ChunkGpu {
    pub terrain: GpuMesh,
    pub buildings: GpuMesh,
    pub ground: glow::Texture,
    /// 지면 그림이 들어왔는가
    pub ready: bool,
    pub paint: Paint,
    /// 지면 그림이 덮는 곳 (조각 좌표): 북서쪽 모서리와 크기(m)
    pub rect: [f64; 4],
}

/// 이번에 그릴 조각과 그 위치
pub struct ChunkDraw<'a> {
    pub gpu: &'a ChunkGpu,
    pub off: [f64; 2],
    /// 감싸는 공
    pub center: [f64; 3],
    pub r: f64,
}

pub struct Renderer {
    pub gl: glow::Context,
    depth: glow::Program,
    main: glow::Program,
    near_shadow: Shadow,
    wide_shadow: Shadow,
    ground: glow::Texture,
    heat: glow::Texture,
    terrain: Option<GpuMesh>,
    buildings: Option<GpuMesh>,
    white: glow::Texture,
    paint: Paint,
}

pub struct View<'a> {
    pub camera: &'a Camera,
    pub width: i32,
    pub height: i32,
    pub sun: [f64; 3],
    pub half: f64,
    pub radius: f64,
    pub low: f64,
    pub high: f64,
    pub selected: f32,
    pub shadows: bool,
    pub heat: bool,
    pub chunks: &'a [ChunkDraw<'a>],
    /// 보는 곳과 거기서 지도를 보여 줄 거리
    pub focus: [f64; 2],
    pub reach: f64,
}

pub type Res<T> = Result<T, String>;

pub unsafe fn program(gl: &glow::Context, vs: &str, fs: &str) -> Res<glow::Program> {
    let p = gl.create_program()?;
    for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            return Err(gl.get_shader_info_log(s));
        }
        gl.attach_shader(p, s);
        gl.delete_shader(s);
    }
    gl.link_program(p);
    if !gl.get_program_link_status(p) {
        return Err(gl.get_program_info_log(p));
    }
    Ok(p)
}

pub unsafe fn texture(gl: &glow::Context, filter: u32) -> Res<glow::Texture> {
    let t = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(t));
    for (k, v) in [
        (glow::TEXTURE_MIN_FILTER, filter),
        (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
        (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
        (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
    }
    Ok(t)
}

unsafe fn shadow(gl: &glow::Context, size: i32) -> Res<Shadow> {
    let tex = texture(gl, glow::LINEAR)?;
    gl.tex_storage_2d(glow::TEXTURE_2D, 1, glow::DEPTH_COMPONENT24, size, size);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL as i32);
    let fbo = gl.create_framebuffer()?;
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(tex), 0);
    if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
        return Err("그림자용 버퍼를 만들지 못했습니다".into());
    }
    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    Ok(Shadow { fbo, tex, size, dirty: true, light: [0.0; 16], texel: 1.0, center: [0.0; 2], half: 0.0 })
}

impl Renderer {
    pub fn new(gl: glow::Context, shadow_size: i32) -> Res<Self> {
        // SAFETY: 모든 GL 호출은 이 컨텍스트가 살아 있는 동안 한 스레드에서만 한다.
        unsafe {
            let depth = program(&gl, DEPTH_VS, DEPTH_FS)?;
            let main = program(&gl, &MAIN_VS.replace("PACK", &format!("{:.1}", engine_core::chunk::PACK)), &[HEAD, COMMON, SURFACE, MAIN_FS].concat())?;
            let size = shadow_size.min(gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE));

            let (near_shadow, wide_shadow) = (shadow(&gl, size)?, shadow(&gl, (size / 2).max(1024))?);

            let ground = texture(&gl, glow::LINEAR_MIPMAP_LINEAR)?;
            let gray = [225u8, 225, 218, 255];
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, 1, 1, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&gray)));
            gl.generate_mipmap(glow::TEXTURE_2D);
            let heat = texture(&gl, glow::LINEAR)?;
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, 1, 1, 0, glow::RED, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&[0])));

            let white = texture(&gl, glow::LINEAR)?;
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, 1, 1, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&[255; 4])));

            gl.enable(glow::DEPTH_TEST);
            gl.enable(glow::CULL_FACE);
            Ok(Renderer {
                gl,
                depth,
                main,
                near_shadow,
                wide_shadow,
                ground,
                heat,
                terrain: None,
                buildings: None,
                white,
                paint: Paint::default(),
            })
        }
    }

    fn free(&self, m: GpuMesh) {
        unsafe {
            self.gl.delete_vertex_array(m.vao);
            self.gl.delete_buffer(m.vbo);
            self.gl.delete_buffer(m.ebo);
        }
    }

    pub fn upload(&self, old: Option<GpuMesh>, m: &Mesh) -> Res<GpuMesh> {
        if let Some(o) = old {
            self.free(o);
        }
        self.upload_raw(m.vertex_bytes(), &m.indices)
    }

    fn upload_raw(&self, vertices: &[u8], indices: &[u32]) -> Res<GpuMesh> {
        let gl = &self.gl;
        unsafe {
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));
            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vertices, glow::STATIC_DRAW);
            let ebo = gl.create_buffer()?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            let idx: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, &idx, glow::STATIC_DRAW);
            for (loc, n, ty, normalized, off) in [
                (0, 3, glow::FLOAT, false, 0),
                (1, 4, glow::BYTE, true, 12),
                (2, 2, glow::FLOAT, false, 16),
                (3, 1, glow::FLOAT, false, 24),
            ] {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, n, ty, normalized, 28, off);
            }
            gl.bind_vertex_array(None);
            Ok(GpuMesh { vao, vbo, ebo, count: indices.len() as i32 })
        }
    }

    pub fn set_terrain(&mut self, m: &Mesh) -> Res<()> {
        let old = self.terrain.take();
        self.terrain = Some(self.upload(old, m)?);
        self.near_shadow.dirty = true;
        Ok(())
    }

    pub fn set_buildings(&mut self, m: &Mesh) -> Res<()> {
        let old = self.buildings.take();
        self.buildings = Some(self.upload(old, m)?);
        self.near_shadow.dirty = true;
        Ok(())
    }

    pub fn invalidate_shadow(&mut self) {
        self.near_shadow.dirty = true;
        self.wide_shadow.dirty = true;
    }

    pub fn make_chunk(&mut self, terrain: (&[u8], &[u32]), buildings: (&[u8], &[u32]), rect: [f64; 4]) -> Res<ChunkGpu> {
        self.wide_shadow.dirty = true;
        Ok(ChunkGpu {
            terrain: self.upload_raw(terrain.0, terrain.1)?,
            buildings: self.upload_raw(buildings.0, buildings.1)?,
            ground: unsafe { texture(&self.gl, glow::LINEAR_MIPMAP_LINEAR)? },
            ready: false,
            paint: Paint::default(),
            rect,
        })
    }
    pub fn free_chunk(&mut self, c: ChunkGpu) {
        self.free(c.terrain);
        self.free(c.buildings);
        unsafe { self.gl.delete_texture(c.ground) };
        self.wide_shadow.dirty = true;
    }
    /// 캔버스나 ImageBitmap을 지면 그림으로 올린다
    pub fn fill(&self, tex: glow::Texture, img: &wasm_bindgen::JsValue, photo: bool) -> Paint {
        use wasm_bindgen::JsCast;
        let gl = &self.gl;
        if let Some(c) = img.dyn_ref::<web_sys::HtmlCanvasElement>() {
            self.fill_canvas(tex, c);
            return Paint { photo, px: c.width() as f32 };
        }
        let Some(b) = img.dyn_ref::<web_sys::ImageBitmap>() else { return Paint::default() };
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d_with_image_bitmap(glow::TEXTURE_2D, 0, glow::RGBA as i32, glow::RGBA, glow::UNSIGNED_BYTE, b);
            gl.generate_mipmap(glow::TEXTURE_2D);
        }
        Paint { photo, px: b.width() as f32 }
    }
    pub fn set_ground(&mut self, img: &wasm_bindgen::JsValue, photo: bool) {
        self.paint = self.fill(self.ground, img, photo);
    }
    pub fn fill_canvas(&self, tex: glow::Texture, canvas: &web_sys::HtmlCanvasElement) {
        let gl = &self.gl;
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d_with_html_canvas(
                glow::TEXTURE_2D, 0, glow::RGBA as i32, glow::RGBA, glow::UNSIGNED_BYTE, canvas,
            );
            gl.generate_mipmap(glow::TEXTURE_2D);
        }
    }

    pub fn set_heat(&self, n: usize, shade: &[u8]) {
        let gl = &self.gl;
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.heat));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, n as i32, n as i32, 0, glow::RED, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(shade)));
        }
    }

    unsafe fn draw_mesh(&self, m: &GpuMesh) {
        self.gl.bind_vertex_array(Some(m.vao));
        self.gl.draw_elements(glow::TRIANGLES, m.count, glow::UNSIGNED_INT, 0);
    }
    unsafe fn draw(&self) {
        for m in [&self.terrain, &self.buildings].into_iter().flatten() {
            self.draw_mesh(m);
        }
    }

    unsafe fn begin_shadow(&self, near: bool, center: [f64; 2], half: f64, v: &View) -> Shadow {
        let (gl, s) = (&self.gl, if near { &self.near_shadow } else { &self.wide_shadow });
        let light = to_f32(&light_matrix(v.sun, center, half, v.low, v.high));
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(s.fbo));
        gl.viewport(0, 0, s.size, s.size);
        gl.clear(glow::DEPTH_BUFFER_BIT);
        gl.use_program(Some(self.depth));
        gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(self.depth, "uLight").as_ref(), false, &light);
        gl.uniform_2_f32(gl.get_uniform_location(self.depth, "uOff").as_ref(), 0.0, 0.0);
        gl.enable(glow::POLYGON_OFFSET_FILL);
        gl.polygon_offset(1.5, 2.0);
        Shadow { fbo: s.fbo, tex: s.tex, size: s.size, dirty: false, light, texel: (half * 2.9 / s.size as f64) as f32, center, half }
    }
    unsafe fn end_shadow(&self) {
        self.gl.disable(glow::POLYGON_OFFSET_FILL);
        self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    }

    /// sky가 있으면 이미 그린 하늘 위에 가까운 땅과 건물만 더한다.
    pub fn render(&mut self, v: &View, sky: Option<&dyn Fn(&glow::Context, glow::Program)>) {
        let up = v.sun[1] > 0.0;
        unsafe {
            if v.shadows && !v.heat && up {
                if self.near_shadow.dirty {
                    let s = self.begin_shadow(true, [0.0; 2], v.half, v);
                    self.draw();
                    self.end_shadow();
                    self.near_shadow = s;
                }
                // 둘레 그림자는 보는 곳을 따라다닌다. 조금 움직일 때마다 다시 그리지 않게 띄엄띄엄 옮긴다
                let (c, half) = (v.focus.map(|f| (f / 200.0).round() * 200.0), v.reach + 150.0);
                let w = &self.wide_shadow;
                if !v.chunks.is_empty() && (w.dirty || w.center != c || w.half != half) {
                    let s = self.begin_shadow(false, c, half, v);
                    let off = self.gl.get_uniform_location(self.depth, "uOff");
                    for d in v.chunks {
                        self.gl.uniform_2_f32(off.as_ref(), d.off[0] as f32, d.off[1] as f32);
                        self.draw_mesh(&d.gpu.terrain);
                        self.draw_mesh(&d.gpu.buildings);
                    }
                    self.end_shadow();
                    self.wide_shadow = s;
                }
            }
            let gl = &self.gl;
            gl.viewport(0, 0, v.width, v.height);
            if sky.is_none() {
                gl.clear_color(0.0, 0.0, 0.0, 0.0);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            }
            let p = self.main;
            gl.use_program(Some(p));
            let u = |n: &str| gl.get_uniform_location(p, n);
            let vp64 = v.camera.view_proj(v.half.max(v.reach));
            let vp = to_f32(&vp64);
            gl.uniform_matrix_4_f32_slice(u("uVP").as_ref(), false, &vp);
            let e = v.camera.eye();
            gl.uniform_3_f32(u("uSun").as_ref(), v.sun[0] as f32, v.sun[1] as f32, v.sun[2] as f32);
            gl.uniform_3_f32(u("uEye").as_ref(), e[0] as f32, e[1] as f32, e[2] as f32);
            let day = ((v.sun[1] + 0.05) / 0.15).clamp(0.0, 1.0);
            for (name, val) in [
                ("uDay", day as f32),
                ("uHalf", v.half as f32),
                ("uRadius", v.radius as f32),
                ("uSelected", v.selected),
                ("uNear", -1.0),
                // 둘레 조각이 아직 없으면 가장자리를 흐리지 않는다
                ("uReach", if v.chunks.is_empty() { 1e6 } else { v.reach as f32 }),
            ] {
                gl.uniform_1_f32(u(name).as_ref(), val);
            }
            gl.uniform_2_f32(u("uOff").as_ref(), 0.0, 0.0);
            gl.uniform_2_f32(u("uFocus").as_ref(), v.focus[0] as f32, v.focus[1] as f32);
            gl.uniform_1_i32(u("uShowShadow").as_ref(), (v.shadows && up) as i32);
            gl.uniform_1_i32(u("uShowHeat").as_ref(), v.heat as i32);
            for (i, (name, tex)) in [("uGround", self.ground), ("uHeat", self.heat), ("uShadow", self.near_shadow.tex)].into_iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + i as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.uniform_1_i32(u(name).as_ref(), i as i32);
            }
            gl.uniform_1_i32(u("uSkyMode").as_ref(), sky.is_some() as i32);
            gl.active_texture(glow::TEXTURE3);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.white));
            gl.uniform_1_i32(u("uLut").as_ref(), 3);
            if let Some(f) = sky {
                f(gl, p);
            }
            let cast = |s: &Shadow| {
                gl.uniform_matrix_4_f32_slice(u("uLight").as_ref(), false, &s.light);
                gl.uniform_1_f32(u("uTexel").as_ref(), s.texel);
                gl.uniform_1_f32(u("uShadowPx").as_ref(), 1.0 / s.size as f32);
                gl.active_texture(glow::TEXTURE2);
                gl.bind_texture(glow::TEXTURE_2D, Some(s.tex));
                gl.active_texture(glow::TEXTURE0);
            };
            // 지붕과 벽이 위성사진의 어디를 볼지: 그림이 덮는 곳과 벽 색을 고르게 펴는 밉 단계
            let paint = |p: Paint, rect: [f64; 4]| {
                gl.uniform_4_f32(u("uRect").as_ref(), rect[0] as f32, rect[1] as f32, (1.0 / rect[2]) as f32, (1.0 / rect[3]) as f32);
                gl.uniform_1_f32(u("uPhoto").as_ref(), if p.photo { (9.0 * p.px as f64 / rect[2]).log2().max(0.0) as f32 } else { -1.0 });
            };
            paint(self.paint, [-v.half, -v.half, v.half * 2.0, v.half * 2.0]);
            cast(&self.near_shadow);
            self.draw();
            if v.chunks.is_empty() {
                return;
            }
            cast(&self.wide_shadow);
            gl.uniform_1_f32(u("uNear").as_ref(), v.half as f32);
            gl.uniform_1_f32(u("uSelected").as_ref(), -9.0);
            let off = u("uOff");
            for d in v.chunks.iter().filter(|d| in_view(&vp64, d.center, d.r)) {
                gl.uniform_2_f32(off.as_ref(), d.off[0] as f32, d.off[1] as f32);
                gl.bind_texture(glow::TEXTURE_2D, Some(d.gpu.ground));
                let r = d.gpu.rect;
                paint(d.gpu.paint, [r[0] + d.off[0], r[1] + d.off[1], r[2], r[3]]);
                self.draw_mesh(&d.gpu.terrain);
                self.draw_mesh(&d.gpu.buildings);
            }
        }
    }
}
