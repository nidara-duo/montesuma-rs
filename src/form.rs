//! Работающая UI-форма из `.vsf`: наведение, нажатия, флажки, ползунки, рамки.

use crate::ctx::*;
use crate::parse::*;
use macroquad::prelude::*;

pub struct Form {
    pub def: FormDef,
    hot: Option<usize>,
    grab: Option<usize>,
    pub off: Vec2,
}

impl Form {
    pub fn new(c: &Ctx, name: &str) -> Form {
        Form { def: c.forms.get(&name.to_lowercase()).cloned().unwrap_or_default(), hot: None, grab: None, off: Vec2::ZERO }
    }
    pub fn id(&mut self, id: i32, f: impl Fn(&mut Elem)) {
        self.def.elems.iter_mut().filter(|e| e.id == id).for_each(f);
    }
    pub fn group(&mut self, g: i32, f: impl Fn(&mut Elem)) {
        self.def.elems.iter_mut().filter(|e| e.group == g).for_each(f);
    }
    pub fn show(&mut self, g: i32, on: bool) {
        self.group(g, |e| e.hidden = !on);
    }
    pub fn text(&mut self, g: i32, s: &str) {
        self.group(g, |e| e.text = Some(s.to_string()));
    }
    /// n-й элемент группы.
    pub fn nth(&mut self, g: i32, n: usize) -> Option<&mut Elem> {
        self.def.elems.iter_mut().filter(|e| e.group == g).nth(n)
    }
    pub fn rect_of(&self, id: i32) -> [f32; 4] {
        self.def.elems.iter().find(|e| e.id == id).map_or([0.; 4], |e| self.rect(e))
    }
    pub fn rect(&self, e: &Elem) -> [f32; 4] {
        [self.def.pos[0] + self.off.x + e.pos[0], self.def.pos[1] + self.off.y + e.pos[1], e.size[0], e.size[1]]
    }
    pub fn hover(&self) -> Option<i32> {
        self.hot.map(|i| self.def.elems[i].id)
    }

    /// Уплотняет строки так, чтобы тексты указанного шрифта не выходили ниже ottom.
    pub fn fit(&mut self, c: &Ctx, font: usize, bottom: f32) {
        for e in self.def.elems.iter_mut().filter(|e| e.font == font && e.text.is_some()) {
            let text = e.text.as_deref().unwrap_or_default();
            let k = e.interval.unwrap_or(1.);
            let st = TextStyle { interval: k, ..ts(font, 1., WHITE4, e.align) };
            let (h, room) = (c.text_h(text, e.size[0], st), bottom - self.def.pos[1] - e.pos[1]);
            if h > room {
                e.interval = Some((k * room / h).max(0.8));
            }
        }
    }

    /// Обрабатывает мышь; возвращает ID нажатого (или сдвинутого) элемента.
    pub fn update(&mut self, c: &mut Ctx) -> Option<i32> {
        let m = c.inp.m;
        let hot = self
            .def
            .elems
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind != Kind::Static && !e.hidden && !e.disabled && e.id >= 0)
            .filter(|(_, e)| inside(m, self.rect(e)))
            .min_by(|a, b| a.1.z.unwrap_or(a.1.pos[2]).total_cmp(&b.1.z.unwrap_or(b.1.pos[2])))
            .map(|x| x.0);
        if hot != self.hot && hot.is_some() {
            c.sfx("MouseOver");
        }
        self.hot = hot;
        c.hover_click |= hot.is_some();
        if c.inp.pressed {
            self.grab = hot;
        }
        let mut out = None;
        if let Some(g) = self.grab {
            let r = self.rect(&self.def.elems[g]);
            let e = &mut self.def.elems[g];
            if e.kind == Kind::Scroller {
                let span = (r[2] - e.scroller[0]).max(1.);
                let v = ((m.x - r[0] - e.scroller[0] * 0.5) / span).clamp(0., 1.);
                if v != e.value {
                    e.value = v;
                    out = Some(e.id);
                }
            } else if c.inp.released && hot == Some(g) {
                if e.kind == Kind::Checkbox {
                    e.checked = !e.checked;
                }
                out = Some(e.id);
                c.sfx("Click");
            }
        }
        if c.inp.released || !c.inp.down {
            self.grab = None;
        }
        out
    }

    pub fn draw(&self, c: &mut Ctx) {
        let base = vec2(self.def.pos[0], self.def.pos[1]) + self.off;
        let fz = self.def.pos[2];
        if let Some(t) = &self.def.tiling {
            draw_frame(c, t, base, self.def.size, fz);
        }
        for (i, e) in self.def.elems.iter().enumerate() {
            if e.hidden {
                continue;
            }
            let (over, press) = (self.hot == Some(i), self.grab == Some(i) && self.hot == Some(i));
            let st = match (e.kind, e.disabled) {
                (Kind::Checkbox, true) if e.checked => "presseddisabled",
                (_, true) => "disabled",
                (Kind::Checkbox, _) if e.checked && over => "overpressed",
                (Kind::Checkbox, _) if e.checked => "pressed",
                (Kind::Button, _) if press => "pressed",
                _ if over => "over",
                _ => "normal",
            };
            let z = fz + e.z.unwrap_or(e.pos[2]);
            let at = base + vec2(e.pos[0], e.pos[1]);
            let col = e.color.unwrap_or(WHITE4);
            if let Some(tn) = &e.tex {
                let t = c.tid(tn);
                let k = e.tex_size.map_or([1., 1.], |s| [c.tex[t].w / s[0], c.tex[t].h / s[1]]);
                let uv = |s: &[f32; 8]| [0, 1, 2, 3].map(|j| vec2(s[j * 2] * k[0], s[j * 2 + 1] * k[1]));
                let s = e.states.get(st).or(if st == "overpressed" { e.states.get("pressed") } else { None });
                if let Some(s) = s.or(e.states.get("normal")) {
                    let sz = e.pic_size.unwrap_or(e.size);
                    if e.kind != Kind::Scroller {
                        let dst = [at.x + e.pic[0], at.y + e.pic[1], sz[0], sz[1]];
                        c.quad(t, rect_pts(dst), uv(s), z, e.blend, col);
                    }
                }
                if let (Kind::Scroller, Some(s)) = (e.kind, e.states.get("scroller")) {
                    let x = at.x + (e.size[0] - e.scroller[0]) * e.value;
                    c.quad(t, rect_pts([x, at.y, e.scroller[0], e.scroller[1]]), uv(s), z, Blend::Alpha, WHITE4);
                }
            }
            if let Some(s) = &e.text {
                let color = e.text_states.get(st).copied().or(e.text_color).unwrap_or(WHITE4);
                let w = e.note_w.unwrap_or(e.size[0]);
                let x = at.x
                    + e.note[0]
                    + match e.align {
                        Align::Center => (e.size[0] - w) * 0.5,
                        Align::Right => e.size[0] - w,
                        _ => 0.,
                    };
                let style = TextStyle {
                    font: e.font,
                    size: e.char_size.unwrap_or([1., 1.]),
                    color,
                    align: e.align,
                    interval: e.interval.unwrap_or(1.),
                };
                c.text(s, x, at.y + e.note[1], w, z, style);
            }
        }
    }
}

/// Рамка окна из углов, сторон (4 тайла по 64 px) и фона.
pub fn draw_frame(c: &mut Ctx, t: &[String; 3], p: Vec2, size: [f32; 2], z: f32) {
    let [w, h] = size;
    let q = 64.;
    for (cx, cy) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
        let s = [cx * q, cy * q, cx * q + q, cy * q + q];
        c.img(&t[0], s, [p.x + cx * (w - q), p.y + cy * (h - q), q, q], z, Blend::Alpha, WHITE4);
    }
    let side = c.tid(&t[1]);
    let (iw, ih) = (w - 2. * q, h - 2. * q);
    c.quad(side, rect_pts([p.x, p.y + q, q, ih]), src_pts([0., 0., 64., ih]), z, Blend::Alpha, WHITE4);
    c.quad(side, rect_pts([p.x + w - q, p.y + q, q, ih]), src_pts([64., 0., 128., ih]), z, Blend::Alpha, WHITE4);
    // верх и низ лежат в атласе повёрнутыми на 90°
    let top = |x: f32| [vec2(x, 0.), vec2(x, iw), vec2(x + 64., iw), vec2(x + 64., 0.)];
    c.quad(side, rect_pts([p.x + q, p.y, iw, q]), top(128.), z, Blend::Alpha, WHITE4);
    c.quad(side, rect_pts([p.x + q, p.y + h - q, iw, q]), top(192.), z, Blend::Alpha, WHITE4);
    c.img(&t[2], [0., 0., iw, ih], [p.x + q, p.y + q, iw, ih], z, Blend::Alpha, WHITE4);
}
