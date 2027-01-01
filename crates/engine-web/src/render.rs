//! WebGL2 렌더러: 태양에서 본 깊이 그림 → 본 화면.

use crate::shaders::*;
use crate::sky_shaders::{COMMON, HEAD, SURFACE};
use engine_core::camera::{light_matrix, to_f32, Camera};
use engine_core::mesh::Mesh;
use glow::HasContext;

pub struct GpuMesh {
    pub vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    pub count: i32,
}

pub struct Renderer {
    pub gl: glow::Context,
    depth: glow::Program,
    main: glow::Program,
    shadow_fbo: glow::Framebuffer,
    shadow_tex: glow::Texture,
    shadow_size: i32,
    shadow_dirty: bool,
    light: [f32; 16],
    texel: f32,
    ground: glow::Texture,
    heat: glow::Texture,
    terrain: Option<GpuMesh>,
    buildings: Option<GpuMesh>,
    white: glow::Texture,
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

impl Renderer {
    pub fn new(gl: glow::Context, shadow_size: i32) -> Res<Self> {
        // SAFETY: 모든 GL 호출은 이 컨텍스트가 살아 있는 동안 한 스레드에서만 한다.
        unsafe {
            let depth = program(&gl, DEPTH_VS, DEPTH_FS)?;
            let main = program(&gl, MAIN_VS, &[HEAD, COMMON, SURFACE, MAIN_FS].concat())?;
            let size = shadow_size.min(gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE));

            let shadow_tex = texture(&gl, glow::LINEAR)?;
            gl.tex_storage_2d(glow::TEXTURE_2D, 1, glow::DEPTH_COMPONENT24, size, size);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL as i32);
            let shadow_fbo = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(shadow_fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(shadow_tex), 0);
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err("그림자용 버퍼를 만들지 못했습니다".into());
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);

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
                shadow_fbo,
                shadow_tex,
                shadow_size: size,
                shadow_dirty: true,
                light: [0.0; 16],
                texel: 1.0,
                ground,
                heat,
                terrain: None,
                buildings: None,
                white,
            })
        }
    }

    pub fn upload(&self, old: Option<GpuMesh>, m: &Mesh) -> Res<GpuMesh> {
        let gl = &self.gl;
        unsafe {
            if let Some(o) = old {
                gl.delete_vertex_array(o.vao);
                gl.delete_buffer(o.vbo);
                gl.delete_buffer(o.ebo);
            }
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));
            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, m.vertex_bytes(), glow::STATIC_DRAW);
            let ebo = gl.create_buffer()?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            let idx: Vec<u8> = m.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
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
            Ok(GpuMesh { vao, vbo, ebo, count: m.indices.len() as i32 })
        }
    }

    pub fn set_terrain(&mut self, m: &Mesh) -> Res<()> {
        let old = self.terrain.take();
        self.terrain = Some(self.upload(old, m)?);
        self.shadow_dirty = true;
        Ok(())
    }

    pub fn set_buildings(&mut self, m: &Mesh) -> Res<()> {
        let old = self.buildings.take();
        self.buildings = Some(self.upload(old, m)?);
        self.shadow_dirty = true;
        Ok(())
    }

    pub fn invalidate_shadow(&mut self) {
        self.shadow_dirty = true;
    }

    pub fn set_ground(&self, canvas: &web_sys::HtmlCanvasElement) {
        let gl = &self.gl;
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.ground));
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

    unsafe fn draw(&self) {
        for m in [&self.terrain, &self.buildings].into_iter().flatten() {
            self.gl.bind_vertex_array(Some(m.vao));
            self.gl.draw_elements(glow::TRIANGLES, m.count, glow::UNSIGNED_INT, 0);
        }
    }

    /// sky가 있으면 이미 그린 하늘 위에 가까운 땅과 건물만 더한다.
    pub fn render(&mut self, v: &View, sky: Option<&dyn Fn(&glow::Context, glow::Program)>) {
        let up = v.sun[1] > 0.0;
        unsafe {
            if self.shadow_dirty && v.shadows && !v.heat && up {
                self.shadow_dirty = false;
                self.light = to_f32(&light_matrix(v.sun, v.half, v.low, v.high));
                self.texel = (v.half * 2.9 / self.shadow_size as f64) as f32;
                let gl = &self.gl;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.shadow_fbo));
                gl.viewport(0, 0, self.shadow_size, self.shadow_size);
                gl.clear(glow::DEPTH_BUFFER_BIT);
                gl.use_program(Some(self.depth));
                gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(self.depth, "uLight").as_ref(), false, &self.light);
                gl.enable(glow::POLYGON_OFFSET_FILL);
                gl.polygon_offset(1.5, 2.0);
                self.draw();
                gl.disable(glow::POLYGON_OFFSET_FILL);
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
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
            let vp = to_f32(&v.camera.view_proj(v.half));
            gl.uniform_matrix_4_f32_slice(u("uVP").as_ref(), false, &vp);
            gl.uniform_matrix_4_f32_slice(u("uLight").as_ref(), false, &self.light);
            let e = v.camera.eye();
            gl.uniform_3_f32(u("uSun").as_ref(), v.sun[0] as f32, v.sun[1] as f32, v.sun[2] as f32);
            gl.uniform_3_f32(u("uEye").as_ref(), e[0] as f32, e[1] as f32, e[2] as f32);
            let day = ((v.sun[1] + 0.05) / 0.15).clamp(0.0, 1.0);
            for (name, val) in [
                ("uDay", day as f32),
                ("uHalf", v.half as f32),
                ("uRadius", v.radius as f32),
                ("uSelected", v.selected),
                ("uTexel", self.texel),
                ("uShadowPx", 1.0 / self.shadow_size as f32),
            ] {
                gl.uniform_1_f32(u(name).as_ref(), val);
            }
            gl.uniform_1_i32(u("uShowShadow").as_ref(), (v.shadows && up) as i32);
            gl.uniform_1_i32(u("uShowHeat").as_ref(), v.heat as i32);
            for (i, (name, tex)) in [("uGround", self.ground), ("uHeat", self.heat), ("uShadow", self.shadow_tex)].into_iter().enumerate() {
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
            gl.active_texture(glow::TEXTURE0);
            self.draw();
        }
    }
}
