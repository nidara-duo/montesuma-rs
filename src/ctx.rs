//! Общий контекст: текстуры, шрифты, очередь отрисовки 1024×768, ввод, звук, тексты.

use crate::audio::Audio;
use crate::parse::*;
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation, PipelineParams, TextureWrap, UniformDesc, UniformType};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;

pub const W: f32 = 1024.;
pub const H: f32 = 768.;
pub type Rgba = [f32; 4];
pub const WHITE4: Rgba = [1., 1., 1., 1.];
pub const YELLOW4: Rgba = [1., 1., 72. / 255., 1.];

pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba {
    [r as f32 / 255., g as f32 / 255., b as f32 / 255., a as f32 / 255.]
}
pub fn fade(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a.clamp(0., 1.)]
}
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Маленький xorshift: логика поля детерминирована и тестируется без окна.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D) >> 16
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
    pub fn f(&mut self) -> f32 {
        (self.next() % 1_000_000) as f32 / 1_000_000.
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

pub struct Tex {
    pub t: Texture2D,
    pub w: f32,
    pub h: f32,
}

struct Item {
    z: f32,
    seq: u32,
    blend: Blend,
    tex: usize,
    v: [Vertex; 4],
}

#[derive(Clone, Copy, Default)]
pub struct Input {
    pub m: Vec2,
    pub pressed: bool,
    pub down: bool,
    pub released: bool,
    pub esc: bool,
    pub enter: bool,
    pub space: bool,
    pub back: bool,
    pub key: bool,
}

#[derive(Clone, Copy)]
pub struct TextStyle {
    pub font: usize,
    pub size: [f32; 2],
    pub color: Rgba,
    pub align: Align,
    pub interval: f32,
}

pub fn ts(font: usize, size: f32, color: Rgba, align: Align) -> TextStyle {
    TextStyle { font, size: [size, size], color, align, interval: 1. }
}

pub struct Ctx {
    pub root: PathBuf,
    pub tex: Vec<Tex>,
    pub names: HashMap<String, usize>,
    pub alias: HashMap<String, String>,
    fonts: Vec<(FontDef, usize)>,
    items: Vec<Item>,
    seq: u32,
    pub zbase: f32,
    /// Сдвиг и общая прозрачность всего, что рисуется (для выезжающих окон).
    pub off: Vec2,
    pub alpha: f32,
    mats: Vec<Material>,
    blit: Option<Material>,
    pub rt: Option<RenderTarget>,
    pub audio: Audio,
    pub inp: Input,
    pub chars: Vec<char>,
    pub dt: f32,
    pub time: f32,
    pub rng: Rng,
    pub str: HashMap<String, String>,
    pub story: Vec<String>,
    pub trophies: Vec<(String, String)>,
    pub shop_txt: HashMap<String, String>,
    pub forms: HashMap<String, FormDef>,
    pub skin: Cfg,
    pub bgc: Cfg,
    pub totem: Cfg,
    pub hover_click: bool,
    pub cursor_flash: f32,
    pub gamma: f32,
    pub hq: bool,
    pub wide: bool,
}

const VERT: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
varying highp vec2 uv;
varying highp vec2 muv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
    muv = normal.xy;
}"#;

fn frag(blend: Blend) -> String {
    let mask = matches!(blend, Blend::MaskA | Blend::MaskB | Blend::MaskAdd | Blend::MaskMul);
    let (decl, m) = if mask {
        // маски бывают и с альфой, и чёрно-белые
        ("uniform sampler2D Mask;", "lowp vec4 mk = texture2D(Mask, muv); t.a *= mk.a * max(mk.r, max(mk.g, mk.b));")
    } else {
        ("", "")
    };
    let out = match blend {
        // картинки для Mul хранятся негативом: чёрное не меняет фон, светлое затемняет
        Blend::Mul => "vec4(t.rgb * color.rgb * (t.a * color.a), 1.0)",
        Blend::MaskMul => "vec4(mix(vec3(1.0), t.rgb * color.rgb, t.a * color.a), 1.0)",
        Blend::Screen => "vec4(t.rgb * color.rgb * (t.a * color.a), 1.0)",
        _ => "t * color",
    };
    format!(
        "#version 100\nvarying highp vec2 uv;\nvarying highp vec2 muv;\nvarying lowp vec4 color;\nuniform sampler2D Texture;\n{decl}\nvoid main() {{ lowp vec4 t = texture2D(Texture, uv); {m} gl_FragColor = {out}; }}"
    )
}

// Увеличение до размера экрана: Catmull-Rom вместо размытого билинейного.
const BLIT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
uniform vec2 Gamma;
vec3 s(vec2 p) { return texture2D(Texture, p / vec2(1024.0, 768.0)).rgb; }
void main() {
    vec3 c;
    if (Gamma.y > 0.5) {
        vec2 p = uv * vec2(1024.0, 768.0);
        vec2 c1 = floor(p - 0.5) + 0.5;
        vec2 f = p - c1;
        vec2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
        vec2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
        vec2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
        vec2 w3 = f * f * (-0.5 + 0.5 * f);
        vec2 w12 = w1 + w2;
        vec2 p0 = c1 - 1.0;
        vec2 p3 = c1 + 2.0;
        vec2 p12 = c1 + w2 / w12;
        c = s(vec2(p12.x, p0.y)) * w12.x * w0.y + s(vec2(p0.x, p12.y)) * w0.x * w12.y
          + s(p12) * w12.x * w12.y + s(vec2(p3.x, p12.y)) * w3.x * w12.y
          + s(vec2(p12.x, p3.y)) * w12.x * w3.y;
        c /= w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    } else {
        c = texture2D(Texture, uv).rgb;
    }
    gl_FragColor = vec4(pow(clamp(c, 0.0, 1.0), vec3(Gamma.x)) * color.rgb, 1.0);
}"#;

fn blend_state(b: Blend) -> BlendState {
    use BlendFactor::*;
    let sa = Value(BlendValue::SourceAlpha);
    let isa = OneMinusValue(BlendValue::SourceAlpha);
    match b {
        Blend::Alpha | Blend::MaskA | Blend::MaskB => BlendState::new(Equation::Add, sa, isa),
        Blend::Add | Blend::MaskAdd => BlendState::new(Equation::Add, sa, One),
        Blend::Mul => BlendState::new(Equation::Add, Zero, OneMinusValue(BlendValue::SourceColor)),
        Blend::MaskMul => BlendState::new(Equation::Add, Value(BlendValue::DestinationColor), Zero),
        Blend::Screen => BlendState::new(Equation::Add, One, OneMinusValue(BlendValue::SourceColor)),
    }
}

const BLENDS: [Blend; 8] =
    [Blend::Alpha, Blend::Add, Blend::Mul, Blend::Screen, Blend::MaskA, Blend::MaskB, Blend::MaskAdd, Blend::MaskMul];

/// Текстуры, у которых UV выходят за край (тайлинг и прокрутка).
const REPEAT: &[&str] = &[
    "thinborder", "back64", "paper", "winback", "winsides", "rollerbase", "newspaperlines", "shopback", "cloud",
    "museumdust", "junglefog", "valleycloud", "treasuryrays", "doorshadow", "bonus5", "lightning", "paintstream",
    "mainback", "sandbox", "unigem",
];

impl Ctx {
    pub fn new(root: PathBuf, mute: bool, seed: u64) -> Ctx {
        let d = root.join("Data");
        let rd = |p: &str| read_text(&d.join(p));
        let mut forms = HashMap::new();
        if let Ok(dir) = std::fs::read_dir(d.join("Forms")) {
            for f in dir.flatten().map(|f| f.path()) {
                if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("vsf")) {
                    let n = f.file_stem().unwrap().to_string_lossy().to_lowercase();
                    forms.insert(n, parse_vsf(&read_text(&f)));
                }
            }
        }
        let mut alias = HashMap::new();
        for l in rd("Forms/Textures.lst").lines() {
            let q: Vec<&str> = l.split('"').collect();
            if q.len() >= 4 {
                let stem = q[1].rsplit_once('.').map_or(q[1], |x| x.0).to_lowercase();
                alias.insert(q[3].to_lowercase(), stem);
            }
        }
        let trophies = parse_blocks(&rd("Txt/Trophies.txt"))
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.split_once('\n').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((s, String::new())))
            .collect();
        let story = parse_blocks(&rd("Txt/Story.txt")).into_iter().filter(|s| !s.is_empty()).map(|s| s.replace("до браться", "добраться")).collect();
        Ctx {
            audio: Audio::new(&root, mute),
            tex: vec![],
            names: HashMap::new(),
            alias,
            fonts: vec![],
            items: Vec::with_capacity(4096),
            seq: 0,
            zbase: 0.,
            off: Vec2::ZERO,
            alpha: 1.,
            mats: vec![],
            blit: None,
            rt: None,
            inp: Input::default(),
            chars: vec![],
            dt: 0.,
            time: 0.,
            rng: Rng(seed | 1),
            str: parse_strings(&rd("Txt/Strings.txt")),
            story,
            trophies,
            shop_txt: parse_shop(&rd("Txt/Shop.txt")),
            forms,
            skin: Cfg::parse(&rd("Config/Skin.cfg")),
            bgc: Cfg::parse(&rd("Config/Background.cfg").replace("GamT1", "GemT1")),
            totem: Cfg::parse(&rd("Config/Totems.cfg")),
            hover_click: false,
            cursor_flash: 0.,
            gamma: 0.5,
            hq: true,
            wide: true,
            root,
        }
    }

    pub fn init_gl(&mut self) {
        for b in BLENDS {
            let mask = b >= Blend::MaskA;
            let m = load_material(
                ShaderSource::Glsl { vertex: VERT, fragment: &frag(b) },
                MaterialParams {
                    pipeline_params: PipelineParams {
                        color_blend: Some(blend_state(b)),
                        alpha_blend: Some(BlendState::new(Equation::Add, BlendFactor::Zero, BlendFactor::One)),
                        ..Default::default()
                    },
                    uniforms: vec![],
                    textures: if mask { vec!["Mask".into()] } else { vec![] },
                },
            )
            .expect("шейдер");
            self.mats.push(m);
        }
        self.blit = Some(
            load_material(
                ShaderSource::Glsl { vertex: VERT, fragment: BLIT },
                MaterialParams { uniforms: vec![UniformDesc::new("Gamma", UniformType::Float2)], ..Default::default() },
            )
            .expect("шейдер вывода"),
        );
        let rt = render_target(W as u32, H as u32);
        rt.texture.set_filter(FilterMode::Linear);
        self.rt = Some(rt);
    }

    pub fn add_tex(&mut self, name: &str, w: u32, h: u32, px: &[u8]) {
        let t = Texture2D::from_rgba8(w as u16, h as u16, px);
        t.set_filter(FilterMode::Linear);
        let n = name.to_lowercase();
        let wrap = if REPEAT.contains(&n.as_str()) { TextureWrap::Repeat } else { TextureWrap::Clamp };
        unsafe {
            get_internal_gl().quad_context.texture_set_wrap(t.raw_miniquad_id(), wrap, wrap);
        }
        self.names.insert(n, self.tex.len());
        self.tex.push(Tex { t, w: w as f32, h: h as f32 });
    }

    pub fn load_fonts(&mut self) {
        for n in ["Font", "GemsDigitsFont", "Big", "Newspaper"] {
            let b = std::fs::read(self.root.join(format!("Data/Fonts/{n}.vfd"))).unwrap_or_default();
            if let (Some(f), Some(&t)) = (parse_vfd(&b), self.names.get(&format!("font_{}", n.to_lowercase()))) {
                self.fonts.push((f, t));
            }
        }
    }

    pub fn s(&self, id: &str) -> String {
        self.str.get(&format!("IDS_{id}_STRING")).cloned().unwrap_or_else(|| id.to_string())
    }
    pub fn sfx(&mut self, n: &str) {
        self.audio.play(n, None);
    }
    pub fn sfx_at(&mut self, n: &str, x: f32) {
        self.audio.play(n, Some(x));
    }
    pub fn tid(&self, name: &str) -> usize {
        let n = name.to_lowercase();
        let n = self.alias.get(&n).unwrap_or(&n);
        self.names.get(n).copied().unwrap_or(0)
    }
    pub fn set_mask(&self, b: Blend, name: &str) {
        let t = &self.tex[self.tid(name)].t;
        self.mats[b as usize].set_texture("Mask", t.weak_clone());
    }

    // ------------------------------------------------------------ рисование

    /// Четырёхугольник: углы на экране, UV в пикселях текстуры, цвет и UV маски на каждую вершину.
    #[allow(clippy::too_many_arguments)]
    pub fn quad4(&mut self, tex: usize, p: [Vec2; 4], uv: [Vec2; 4], z: f32, blend: Blend, c: [Rgba; 4], muv: [Vec2; 4]) {
        let Some(t) = self.tex.get(tex) else { return };
        let (tw, th) = (t.w, t.h);
        let mk = |i: usize| {
            let c = c[i];
            let b = |x: f32| (x.clamp(0., 1.) * 255.) as u8;
            Vertex {
                position: vec3(p[i].x + self.off.x, p[i].y + self.off.y, 0.),
                uv: vec2(uv[i].x / tw, uv[i].y / th),
                color: [b(c[0]), b(c[1]), b(c[2]), b(c[3] * self.alpha)],
                normal: vec4(muv[i].x, muv[i].y, 0., 0.),
            }
        };
        let v = [mk(0), mk(1), mk(2), mk(3)];
        self.seq += 1;
        self.items.push(Item { z: self.zbase + z, seq: self.seq, blend, tex, v });
    }
    pub fn quad(&mut self, tex: usize, p: [Vec2; 4], uv: [Vec2; 4], z: f32, blend: Blend, c: Rgba) {
        self.quad4(tex, p, uv, z, blend, [c; 4], [Vec2::ZERO; 4]);
    }
    /// `src` = x0 y0 x1 y1 в текстуре, `dst` = x y w h на экране.
    pub fn img(&mut self, tex: &str, src: [f32; 4], dst: [f32; 4], z: f32, blend: Blend, c: Rgba) {
        let t = self.tid(tex);
        self.quad(t, rect_pts(dst), src_pts(src), z, blend, c);
    }
    /// Спрайт с центром, размером и поворотом (радианы).
    #[allow(clippy::too_many_arguments)]
    pub fn spr(&mut self, tex: &str, src: [f32; 4], at: Vec2, size: Vec2, ang: f32, z: f32, blend: Blend, c: Rgba) {
        let t = self.tid(tex);
        self.quad(t, rot_pts(at, size, ang), src_pts(src), z, blend, c);
    }
    pub fn full(&self, tex: &str) -> [f32; 4] {
        let t = &self.tex[self.tid(tex)];
        [0., 0., t.w, t.h]
    }
    /// Светящееся пятно: вся текстура, аддитивно.
    pub fn glow(&mut self, tex: &str, at: Vec2, size: f32, ang: f32, z: f32, c: Rgba) {
        let s = self.full(tex);
        self.spr(tex, s, at, vec2(size, size), ang, z, Blend::Add, c);
    }
    pub fn rect(&mut self, dst: [f32; 4], z: f32, blend: Blend, c: Rgba) {
        self.img("white", [1., 1., 3., 3.], dst, z, blend, c);
    }

    // ------------------------------------------------------------ текст

    fn encode(s: &str) -> Vec<u8> {
        encoding_rs::WINDOWS_1251.encode(s).0.into_owned()
    }
    fn width_b(&self, b: &[u8], font: usize, sx: f32) -> f32 {
        let Some((f, _)) = self.fonts.get(font) else { return 0. };
        let u = f.ch * sx;
        b.iter().map(|&c| if c == b' ' { f.space * u } else { f.glyphs[c as usize].adv * u }).sum()
    }
    /// Перенос по словам. Второе поле — последняя строка абзаца (её не растягиваем).
    fn wrap(&self, s: &str, w: f32, font: usize, sx: f32) -> Vec<(Vec<u8>, bool)> {
        let mut out = vec![];
        for para in s.split('\n') {
            let mut line: Vec<u8> = vec![];
            for word in para.split(' ') {
                let wb = Self::encode(word);
                let mut t = line.clone();
                if !line.is_empty() {
                    t.push(b' ');
                }
                t.extend(&wb);
                if !line.is_empty() && w > 0. && self.width_b(&t, font, sx) > w {
                    out.push((std::mem::replace(&mut line, wb), false));
                } else {
                    line = t;
                }
            }
            out.push((line, true));
        }
        out
    }
    pub fn text_h(&self, s: &str, w: f32, st: TextStyle) -> f32 {
        let Some((f, _)) = self.fonts.get(st.font) else { return 0. };
        self.wrap(s, w, st.font, st.size[0]).len() as f32 * f.line * f.ch * st.size[1] * st.interval
    }
    pub fn text(&mut self, s: &str, x: f32, y: f32, w: f32, z: f32, st: TextStyle) {
        if s.trim().is_empty() || self.fonts.len() <= st.font {
            return;
        }
        let lines = self.wrap(s, w, st.font, st.size[0]);
        let (f, tex) = self.fonts[st.font].clone();
        let (uw, uh) = (f.ch * st.size[0], f.ch * st.size[1]);
        let step = f.line * uh * st.interval;
        let (tw, th) = (self.tex[tex].w, self.tex[tex].h);
        for (i, (l, last)) in lines.iter().enumerate() {
            let lw = self.width_b(l, st.font, st.size[0]);
            let mut extra = 0.;
            let mut cx = match st.align {
                Align::Center => x + (w - lw) * 0.5,
                Align::Right => x + w - lw,
                Align::Left => x,
                Align::Width => {
                    let sp = l.iter().filter(|c| **c == b' ').count();
                    if !last && sp > 0 {
                        extra = (w - lw) / sp as f32;
                    }
                    x
                }
            };
            let ly = y + i as f32 * step;
            for &b in l {
                if b == b' ' {
                    cx += f.space * uw + extra;
                    continue;
                }
                let g = f.glyphs[b as usize];
                let (mut gx, mut gy) = (cx + g.bx * uw, ly + g.oy * uh);
                if st.size == [1., 1.] {
                    (gx, gy) = (gx.round(), gy.round()); // чёткие буквы без пересчёта пикселей
                }
                let d = [gx, gy, g.w * uw, g.h * uh];
                let s = [g.uv[0] * tw, g.uv[1] * th, g.uv[2] * tw, g.uv[3] * th];
                self.quad(tex, rect_pts(d), src_pts(s), z, Blend::Alpha, st.color);
                cx += g.adv * uw;
            }
        }
    }
    /// Текст, центрированный по точке (в т.ч. многострочный).
    pub fn text_c(&mut self, s: &str, at: Vec2, z: f32, st: TextStyle) {
        let h = self.text_h(s, 0., st);
        self.text(s, at.x - 600., at.y - h * 0.5, 1200., z, TextStyle { align: Align::Center, ..st });
    }

    // ------------------------------------------------------------ кадр

    pub fn draw_cursor(&mut self) {
        let m = self.inp.m;
        self.zbase = -1.0e6;
        self.img("cursor", [0., 0., 32., 32.], [m.x - 2., m.y - 2., 32., 32.], 0., Blend::Alpha, WHITE4);
        if self.cursor_flash > 0. {
            let f = self.cursor_flash;
            self.glow("cursoradd", m + vec2(6., 8.), 100. - 40. * f, 0., -1., [1., 1., 1., f]);
        }
        self.zbase = 0.;
    }

    /// Сортирует очередь и рисует кадр в буфер 1024×768.
    pub fn flush(&mut self) {
        self.items.sort_by(|a, b| b.z.total_cmp(&a.z).then(a.seq.cmp(&b.seq)));
        let mut cam = Camera2D::from_display_rect(Rect::new(0., 0., W, H));
        cam.render_target = self.rt.clone();
        set_camera(&cam);
        clear_background(BLACK);
        let mut cur: Option<(Blend, usize)> = None;
        const IDX: [u16; 6] = [0, 1, 2, 0, 2, 3];
        for it in &self.items {
            if cur != Some((it.blend, it.tex)) {
                if cur.map(|c| c.0) != Some(it.blend) {
                    gl_use_material(&self.mats[it.blend as usize]);
                }
                cur = Some((it.blend, it.tex));
                unsafe {
                    let gl = get_internal_gl().quad_gl;
                    gl.texture(Some(&self.tex[it.tex].t));
                    gl.draw_mode(DrawMode::Triangles);
                }
            }
            unsafe {
                get_internal_gl().quad_gl.geometry(&it.v, &IDX);
            }
        }
        gl_use_default_material();
        self.items.clear();
        self.seq = 0;
        self.zbase = 0.;
        self.off = Vec2::ZERO;
        self.alpha = 1.;
    }

    /// Выводит буфер в окно с сохранением пропорций 4:3 (строки буфера в OpenGL идут снизу вверх).
    pub fn present(&self) {
        set_default_camera();
        clear_background(BLACK);
        let (Some(rt), Some(blit)) = (&self.rt, &self.blit) else { return };
        let (sw, sh) = (screen_width(), screen_height());
        let sc = (sw / W).min(sh / H);
        let (dw, dh) = (W * sc, H * sc);
        let (ox, oy) = (((sw - dw) * 0.5).floor(), ((sh - dh) * 0.5).floor());
        let g = if self.gamma < 0.5 { 1.6 - self.gamma * 1.2 } else { 1. - (self.gamma - 0.5) * 0.8 };
        gl_use_material(blit);
        if self.wide && ox > 1. {
            // поля по бокам — затемнённое продолжение картинки
            blit.set_uniform("Gamma", vec2(g, 0.));
            let part = ox / dw * W;
            let dim = Color::new(0.15, 0.15, 0.15, 1.);
            for (x, sx) in [(0., 0.), (sw - ox, W - part)] {
                draw_texture_ex(
                    &rt.texture,
                    x,
                    oy,
                    dim,
                    DrawTextureParams {
                        dest_size: Some(vec2(ox, dh)),
                        source: Some(Rect::new(sx, 0., part, H)),
                        flip_x: true,
                        flip_y: true,
                        ..Default::default()
                    },
                );
            }
        }
        blit.set_uniform("Gamma", vec2(g, if self.hq && sc != 1. { 1. } else { 0. }));
        draw_texture_ex(&rt.texture, ox, oy, WHITE, DrawTextureParams { dest_size: Some(vec2(dw, dh)), flip_y: true, ..Default::default() });
        gl_use_default_material();
    }

    pub fn mouse_virtual() -> Vec2 {
        let (mx, my) = mouse_position();
        let (sw, sh) = (screen_width(), screen_height());
        let sc = (sw / W).min(sh / H).max(0.01);
        vec2(((mx - (sw - W * sc) * 0.5) / sc).clamp(0., W), ((my - (sh - H * sc) * 0.5) / sc).clamp(0., H))
    }
}

pub fn rect_pts(d: [f32; 4]) -> [Vec2; 4] {
    let [x, y, w, h] = d;
    [vec2(x, y), vec2(x + w, y), vec2(x + w, y + h), vec2(x, y + h)]
}
pub fn src_pts(s: [f32; 4]) -> [Vec2; 4] {
    [vec2(s[0], s[1]), vec2(s[2], s[1]), vec2(s[2], s[3]), vec2(s[0], s[3])]
}
pub fn rot_pts(at: Vec2, size: Vec2, ang: f32) -> [Vec2; 4] {
    let r = Vec2::from_angle(ang);
    let h = size * 0.5;
    [vec2(-h.x, -h.y), vec2(h.x, -h.y), h, vec2(-h.x, h.y)].map(|p| at + r.rotate(p))
}
pub fn inside(p: Vec2, d: [f32; 4]) -> bool {
    p.x >= d[0] && p.y >= d[1] && p.x < d[0] + d[2] && p.y < d[1] + d[3]
}
/// Подставляет значения вместо `%d` / `%s` по порядку.
pub fn fmt(s: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    let mut a = args.iter();
    while let Some(c) = it.next() {
        if c == '%' && matches!(it.peek(), Some('d') | Some('s')) {
            it.next();
            out.push_str(a.next().unwrap_or(&""));
        } else {
            out.push(c);
        }
    }
    out
}
/// 1234567 → «1 234 567»
pub fn spaced(n: i64) -> String {
    let s = n.abs().to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(' ');
        }
        o.push(c);
    }
    if n < 0 { format!("-{o}") } else { o }
}
pub fn mmss(t: f32) -> String {
    let t = t.max(0.) as i32;
    format!("{}:{:02}", t / 60, t % 60)
}
