//! Живые фоны: главное меню и пять эпизодов (`Background.cfg`).

use crate::ctx::*;
use crate::parse::Blend;
use crate::vfx::Vfx;
use macroquad::prelude::*;
use std::f32::consts::TAU;

struct Leaf {
    p: Vec2,
    v: f32,
    ph: f32,
    kind: usize,
    t: f32,
}

#[derive(Default)]
pub struct Bg {
    pub scene: String,
    t: f32,
    /// Сколько пьедесталов эпизода уже горит.
    pub lit: usize,
    light: Option<(f32, bool, bool)>,
    /// Открытие врат / сундука, секунды с начала.
    pub finale: Option<f32>,
    leaves: Vec<Leaf>,
    leaf_t: f32,
    eye: f32,
    lips: (f32, usize),
    shift: f32,
    glints: Vec<(Vec2, f32)>,
    pub vfx: Vfx,
}

const Z: f32 = 100.;

impl Bg {
    pub fn set(&mut self, scene: &str, lit: usize) {
        if self.scene != scene {
            *self = Bg { scene: scene.to_string(), ..Default::default() };
        }
        self.lit = lit;
        self.light = None;
        self.finale = None;
    }
    /// Зажечь следующий пьедестал.
    pub fn light_next(&mut self) {
        self.light = Some((0., false, false));
    }
    pub fn finale(&mut self, c: &mut Ctx) {
        self.finale = Some(0.);
        c.sfx(if self.scene == "Door" { "Door" } else { "Treasure" });
    }
    pub fn busy(&self) -> bool {
        self.light.is_some() || self.finale.is_some_and(|t| t < self.finale_len())
    }
    pub fn finale_len(&self) -> f32 {
        if self.scene == "Door" { 4.5 } else { 6. }
    }
    /// Дорисовать всё сразу (щелчок во время анимации).
    pub fn skip(&mut self) {
        if self.light.take().is_some() {
            self.lit += 1;
        }
        if let Some(t) = self.finale.as_mut() {
            *t = t.max(if self.scene == "Door" { 4.5 } else { 6. });
        }
    }
    fn count(&self, c: &Ctx) -> usize {
        (1..20).take_while(|i| c.bgc.get(&self.scene, &format!("Gem{i}")).is_some()).count()
    }

    pub fn update(&mut self, c: &mut Ctx) {
        let dt = c.dt;
        self.t += dt;
        self.vfx.update(dt);
        if let Some((t, s1, s2)) = self.light.as_mut() {
            if !std::mem::replace(s1, true) {
                c.audio.play("Museum", None);
            }
            *t += dt;
            if *t > 0.9 && !std::mem::replace(s2, true) {
                c.audio.play("Flare", None);
                let at = c.bgc.arr::<3>(&self.scene, &format!("Flare{}", self.lit + 1));
                let col = c.bgc.color(&self.scene, &format!("FlareColor{}", self.lit + 1));
                if let (Some(a), Some(col)) = (at, col) {
                    self.vfx.burst(c, "spark", vec2(a[0], a[1]), col, 40, 260., 14., 1.2);
                }
            }
            if self.light.unwrap().0 > 1.6 {
                self.light = None;
                self.lit += 1;
            }
        }
        if let Some(t) = self.finale.as_mut() {
            *t += dt;
            let t = *t;
            if self.scene == "Door" && t > 0.5 && t < 3.5 {
                for _ in 0..2 {
                    let x = c.rng.range(366., 536.);
                    let col = rgba(247, 217, 107, 110);
                    self.vfx.puff(c, "sand", vec2(x, c.rng.clone().range(190., 440.)), vec2(0., 60.), 200., col, [14., 34.], 0.9, Blend::Alpha);
                }
            } else if self.scene == "Treasury" && t > 1. && t < 5. {
                let a = c.rng.range(0., TAU);
                let v = Vec2::from_angle(a) * c.rng.range(150., 600.);
                let src = c.full("spark");
                self.vfx.parts.push(crate::vfx::Part {
                    tex: "spark",
                    src,
                    pos: vec2(480., 434.),
                    vel: v,
                    grav: 0.,
                    drag: 1.2,
                    size: [32., 10.],
                    ang: 0.,
                    spin: 0.,
                    color: rgba(255, 255, 40, 255),
                    t: 0.,
                    life: 1.6,
                    z: 45.,
                    blend: Blend::Add,
                });
            }
        }
        match self.scene.as_str() {
            "MainMenu" => {
                let over = inside(c.inp.m, [24., 232., 382., 352.]);
                self.shift = (self.shift + if over { dt } else { -dt } / 0.6).clamp(0., 1.);
                self.eye -= dt;
                if self.eye < -3. && c.rng.f() < 0.25 * dt * 2. {
                    self.eye = 0.14;
                }
                self.lips.0 -= dt;
                if self.lips.0 < -5. && c.rng.f() < 0.3 * dt {
                    self.lips = (1.4, 0);
                }
                self.leaf_t += dt;
                if self.leaf_t > 0.8 && self.leaves.len() < 8 {
                    self.leaf_t = 0.;
                    self.leaves.push(Leaf {
                        p: vec2(c.rng.range(0., 290.), c.rng.range(12., 236.)),
                        v: c.rng.range(45., 100.),
                        ph: c.rng.range(0., TAU),
                        kind: c.rng.below(3),
                        t: 0.,
                    });
                }
                for l in self.leaves.iter_mut() {
                    l.t += dt;
                    l.p.y += l.v * dt * (0.6 + 0.4 * (l.t * 2.).sin().abs());
                }
                self.leaves.retain(|l| l.p.y < 740.);
            }
            "Jungle" => {
                self.leaf_t += dt;
                if self.leaf_t > 0.02 {
                    self.leaf_t = 0.;
                    let x = c.rng.range(298., 796.);
                    let k = (x - 298.) / 498.;
                    self.glints.push((vec2(x, 576. - 80. * k - c.rng.f() * 102.), 0.));
                }
                self.glints.iter_mut().for_each(|g| g.1 += dt);
                self.glints.retain(|g| g.1 < 0.5);
            }
            _ => {}
        }
    }

    pub fn draw(&self, c: &mut Ctx) {
        let s = self.scene.clone();
        let t = self.t;
        match s.as_str() {
            "" => return,
            "MainMenu" => return self.menu(c),
            _ => c.img(&s, [0., 0., 1024., 768.], [0., 0., 1024., 768.], Z, Blend::Alpha, WHITE4),
        }
        let full = [0., 0., 1024., 768.];
        // медленно вращающиеся лучи солнца
        if let Some(cn) = c.bgc.arr::<2>(&s, "FlareCenter") {
            let tex = if s == "Valley" { "valleyflarerays" } else { "jungleflarerays" };
            let k = 0.55 + 0.1 * (t * 0.7).sin();
            c.glow(tex, vec2(cn[0], cn[1]), 714., -t * TAU / 61., Z - 2., [1., 1., 1., k]);
        }
        match s.as_str() {
            "Museum" => {
                c.set_mask(Blend::MaskA, "museumdustmask");
                let tex = c.tid("museumdust");
                for v in [[0.018, 0.032], [0.028, 0.05]] {
                    let o = vec2(v[0], v[1]) * t * 256.;
                    let uv = [vec2(0., 0.), vec2(1024., 0.), vec2(1024., 768.), vec2(0., 768.)].map(|p| p - o);
                    let m = [vec2(0., 0.), vec2(1., 0.), vec2(1., 0.75), vec2(0., 0.75)];
                    c.quad4(tex, rect_pts(full), uv, Z - 3., Blend::MaskA, [WHITE4; 4], m);
                }
            }
            "Jungle" => {
                c.set_mask(Blend::MaskAdd, "junglemask");
                let tex = c.tid("junglefog");
                let o = t * 0.1 * 256.;
                let uv = [vec2(0., 0.), vec2(740., 0.), vec2(740., 256.), vec2(0., 256.)].map(|p| p - vec2(o, 0.));
                let m = [vec2(0., 0.), vec2(1., 0.), vec2(1., 0.9), vec2(0., 0.9)];
                c.quad4(tex, rect_pts([192., 242., 740., 332.]), uv, Z - 3., Blend::MaskAdd, [[1., 1., 1., 0.5]; 4], m);
                // солнечные зайчики на реке
                c.set_mask(Blend::MaskB, "jungleflashmask");
                let tex = c.tid("white");
                for (p, gt) in &self.glints {
                    let a = (gt / 0.5 * std::f32::consts::PI).sin() * 0.47;
                    let d = [p.x - 3., p.y, 6., 1.5];
                    let m = rect_pts(d).map(|q| vec2((q.x - 298.) / 498., (q.y - 394.) / 182.));
                    c.quad4(tex, rect_pts(d), src_pts([1., 1., 3., 3.]), Z - 4., Blend::MaskB, [[0.86, 0.9, 0.82, a]; 4], m);
                }
            }
            "Valley" => {
                // облака «потолком», уходящим к горизонту
                c.set_mask(Blend::MaskAdd, "valleymask");
                let tex = c.tid("valleycloud");
                const ROWS: i32 = 12;
                for i in 0..ROWS {
                    let row = |i: i32| {
                        let y = i as f32 / ROWS as f32 * 248.;
                        let d = 330. / (330. - y);
                        (y, d)
                    };
                    let ((y0, d0), (y1, d1)) = (row(i), row(i + 1));
                    let uv = |x: f32, d: f32| {
                        vec2(((x - 386.) * d * 0.001 - 0.02 * t) * 256., (d * 0.55 - 0.05 * t) * 256.)
                    };
                    let p = [vec2(0., y0), vec2(1024., y0), vec2(1024., y1), vec2(0., y1)];
                    let u = [uv(0., d0), uv(1024., d0), uv(1024., d1), uv(0., d1)];
                    let m = p.map(|q| vec2(q.x / 1024., q.y / 256.));
                    c.quad4(tex, p, u, Z - 3., Blend::MaskAdd, [[1., 1., 1., 0.4]; 4], m);
                }
            }
            "Door" => self.door(c),
            "Treasury" => self.treasury(c),
            _ => {}
        }
        // кристаллы на пьедесталах, лучи и блики
        let n = self.count(c);
        for i in 1..=n + 1 {
            let k = if i <= self.lit || (i == n + 1 && self.lit >= n) {
                [1., 1., 1.]
            } else if let Some((lt, ..)) = self.light.filter(|_| i == self.lit + 1 || (i == n + 1 && self.lit + 1 == n)) {
                [lt / 0.5, (lt - 0.5) / 0.4, (lt - 0.9) / 0.25].map(|x| x.clamp(0., 1.))
            } else {
                continue;
            };
            let i = i.to_string();
            if let (Some(d), Some(src)) = (c.bgc.arr::<4>(&s, &format!("Gem{i}")), c.bgc.arr::<4>(&s, &format!("GemT{i}"))) {
                // кусок картинки обязан лежать под туманом и облаками
                c.img(&s, src, d, Z - 0.5, Blend::Alpha, [1., 1., 1., k[0]]);
            }
            if let (Some(d), Some(src)) = (c.bgc.arr::<4>(&s, &format!("Ray{i}")), c.bgc.arr::<4>(&s, &format!("RayT{i}"))) {
                let ang = c.bgc.f(&s, &format!("Angle{i}"), 0.).to_radians();
                let tex = c.tid(&s);
                let sz = vec2(d[2], d[3]);
                let a = k[1] * (0.8 + 0.14 * (t * 1.3 + d[0]).sin());
                c.quad(tex, rot_pts(vec2(d[0], d[1]) + sz * 0.5, sz, ang), src_pts(src), Z - 12., Blend::Add, [1., 1., 1., a]);
            }
            if let Some(f) = c.bgc.arr::<3>(&s, &format!("Flare{i}")) {
                let col = c.bgc.color(&s, &format!("FlareColor{i}")).unwrap_or(WHITE4);
                let sz = f[2] * (1. + 0.06 * (t * 0.9 + f[0]).sin());
                c.glow("flare", vec2(f[0], f[1]), sz, t * 0.1, Z - 14., fade(col, col[3] * k[2]));
            }
        }
        self.vfx.draw(c);
    }

    fn door(&self, c: &mut Ctx) {
        let t = self.t;
        c.set_mask(Blend::MaskAdd, "doormask");
        let tex = c.tid("doorshadow");
        let far = vec2((t * 0.947).sin() * 2., (t * 1.21).sin());
        let near = vec2((t * 1.1).sin() * 5., (t * 0.96).sin() * 3.);
        let uv = [vec2(32., 0.) + far, vec2(478., 0.) + far, vec2(478., 120.) + near, vec2(32., 120.) + near];
        let m = [vec2(0., 0.), vec2(1., 0.), vec2(1., 1.), vec2(0., 1.)];
        c.quad4(tex, rect_pts([0., 512., 1024., 256.]), uv, Z - 3., Blend::MaskAdd, [[1., 1., 1., 0.35]; 4], m);
        if let Some(ft) = self.finale {
            // врата медленно уходят вниз, открывая ход
            let k = smooth((ft - 0.5) / 3.);
            let (x, y, w, h) = (366., 187., 170., 268.);
            c.img("doorfoliage", [1., 718., 167., 976.], [x, y, w, h], Z - 5., Blend::Alpha, WHITE4);
            let jit = if k > 0. && k < 1. { (t * 55.).sin() * 1.2 } else { 0. };
            let vis = 1. - k;
            if vis > 0.01 {
                let src = [176., 718., 334., 718. + 256. * vis];
                c.img("doorfoliage", src, [x + jit, y + h * k, w, h * vis], Z - 6., Blend::Alpha, WHITE4);
            }
            c.glow("halo1", vec2(451., 330.), 420. * k, t * 0.2, Z - 7., [1., 0.85, 0.4, 0.5 * k]);
        }
        let m1 = vec2((t * 1.1).sin() * 6., (t * 0.9).sin() * -1.);
        let m2 = vec2((t * 1.).sin() * 3.5, (t * 0.85).sin() * -4.);
        let tex = c.tid("doorfoliage");
        let sway = |d: [f32; 4], m: Vec2, z: f32, src: [f32; 4], c: &mut Ctx| {
            let mut p = rect_pts(d);
            p[2] += m;
            p[3] += m;
            c.quad(tex, p, src_pts(src), z, Blend::Alpha, WHITE4);
        };
        sway([-8., -8., 420., 304.], m1, Z - 20., [0., 0., 420., 304.], c);
        sway([524., -8., 508., 342.], m2, Z - 20., [2., 353., 510., 695.], c);
    }

    fn treasury(&self, c: &mut Ctx) {
        let t = self.t;
        c.set_mask(Blend::MaskAdd, "treasurymask");
        let tex = c.tid("treasuryrays");
        let base = [vec2(0., 0.1), vec2(1.25, 0.1), vec2(1., 1.1), vec2(-0.25, 1.1)];
        let mv = 768. / 896.;
        let mu = 1.;
        let m = [vec2(0., 0.), vec2(mu, 0.), vec2(mu, mv), vec2(0., mv)];
        for (i, v) in [vec2(0.08, 0.), vec2(-0.05, 0.02)].iter().enumerate() {
            let uv = base.map(|b| vec2(b.x * 4. + v.x * t, b.y.min(0.98)) * 64.);
            let a = 0.35 + 0.15 * (t * 0.4 + i as f32 * 2.).sin();
            c.quad4(tex, rect_pts([0., 0., 896., 768.]), uv, Z - 3., Blend::MaskAdd, [[1., 1., 1., a]; 4], m);
        }
        c.set_mask(Blend::MaskA, "treasurymask");
        let tex = c.tid("museumdust");
        let o = vec2(0.028, 0.05) * t * 256.;
        let uv = [vec2(0., 0.), vec2(896., 0.), vec2(896., 768.), vec2(0., 768.)].map(|p| p - o);
        c.quad4(tex, rect_pts([0., 0., 896., 768.]), uv, Z - 4., Blend::MaskA, [[1., 1., 1., 0.8]; 4], m);
        let f = self.finale.unwrap_or(0.);
        let open = smooth((f - 3.) / 1.2);
        let at = vec2(480., 434.);
        if f > 0.5 {
            // лучи бьют из трещин, сундук дрожит и растворяется, открывая Календарь
            let k = ((f - 0.5) / 2.).min(1.) * (1. - smooth((f - 4.8) / 1.2) * 0.6);
            for i in 0..14 {
                let a = i as f32 / 14. * TAU + t * 0.25 + (i * i) as f32;
                let len = 240. * k * (0.7 + 0.3 * (t * 3. + i as f32).sin());
                let d = Vec2::from_angle(a);
                let tx = c.tid("spark");
                c.quad(tx, rot_pts(at + d * len * 0.5, vec2(len, 26.), a), src_pts([32., 0., 64., 64.]), Z - 9., Blend::Add, [1., 1., 0.32, 0.75 * k]);
            }
            c.glow("halo1", at, 620. * k, t * 0.3, Z - 9., [1., 1., 0.63, 0.8 * k]);
        }
        if open < 1. && !(self.finale.is_none() && self.lit > self.count(c)) {
            let jit = if f > 0.5 { vec2((t * 47.).sin(), (t * 61.).cos()) * f.min(3.) } else { Vec2::ZERO };
            let g = 1. + open * 0.25;
            let (w, h) = (302. * g, 264. * g);
            let d = [329. + 151. - w / 2. + jit.x, 302. + 132. - h / 2. + jit.y, w, h];
            c.img("treasuryelements", [0., 232., 302., 496.], d, Z - 8., Blend::Alpha, [1., 1., 1., 1. - open]);
        }
    }

    fn menu(&self, c: &mut Ctx) {
        let t = self.t;
        let v = |k: &str| c.bgc.arr::<2>("MainMenu", k).unwrap_or([0.; 2]);
        let (md, w1, w2) = (v("MapDisp"), v("MapW1"), v("MapW2"));
        let hd = v("HairDisp");
        let wob = |d: [f32; 2]| {
            vec2(
                d[0] * ((t * w1[0]).sin() + (t * w2[0]).sin()) * 0.5,
                d[1] * ((t * w1[1]).sin() + (t * w2[1]).sin()) * 0.5,
            )
        };
        let (map, hair) = (wob(md), wob(hd));
        c.img("mainback", [0., 0., 1024., 768.], [0., 0., 1024., 768.], Z, Blend::Alpha, WHITE4);
        // облака за пирамидой
        c.set_mask(Blend::MaskA, "mainskymask");
        let tex = c.tid("mainback");
        let o = t * 0.005 * 1024.;
        let uv = [vec2(o, 781.), vec2(512. + o, 781.), vec2(512. + o, 988.), vec2(o, 988.)];
        let m = [vec2(0., 0.), vec2(254. / 256., 0.), vec2(254. / 256., 104. / 128.), vec2(0., 104. / 128.)];
        c.quad4(tex, rect_pts([262., 0., 762., 312.]), uv, Z - 0.5, Blend::MaskA, [WHITE4; 4], m);
        for i in 0..8 {
            let g = |k: &str| c.bgc.vec("MainMenu", &format!("{k}{i}"));
            let (p, s, src) = (g("Sprite"), g("SpriteSize"), g("SpriteT"));
            let z = g("SpriteZOrder")[0];
            let mut src = [src[0], src[1], src[2], src[3]];
            let mut d = rect_pts([p[0], p[1], s[0], s[1]]);
            let mut bl = Blend::Alpha;
            match i {
                0 => bl = Blend::Screen,
                4 => {
                    if self.eye <= 0. {
                        continue;
                    }
                    src = [127., 957., 199., 987.];
                }
                5 => {
                    if self.lips.0 <= 0. {
                        continue;
                    }
                    let k = ((1.4 - self.lips.0) * 7.) as usize;
                    if k % 3 == 2 {
                        continue;
                    }
                    src = if k % 3 == 0 { [201., 957., 252., 985.] } else { [254., 957., 305., 985.] };
                }
                2 | 6 => {
                    d[2] += hair;
                    d[3] += hair;
                }
                7 => {
                    d[2] += map;
                    d[3] += map;
                }
                _ => {}
            }
            let tex = c.tid("mainelements");
            c.quad(tex, d, src_pts(src), z, bl, WHITE4);
        }
        // листва слева — сетка 2×2 с лёгкой рябью
        let tex = c.tid("mainelements");
        let pt = |i: usize, j: usize| {
            let f = vec2(i as f32 / 2., j as f32 / 2.);
            let ph = (i * 2 + j * 3) as f32;
            let n = vec2((t + ph).sin() * 4., (t * 0.83 + ph * 1.7).sin() * 3.);
            (vec2(f.x * 476., f.y * 716.), vec2(4. + f.x * 472., 4. + f.y * 712.) + n)
        };
        for i in 0..2 {
            for j in 0..2 {
                let q = [pt(i, j), pt(i + 1, j), pt(i + 1, j + 1), pt(i, j + 1)];
                c.quad(tex, q.map(|x| x.0), q.map(|x| x.1), 92., Blend::Alpha, WHITE4);
            }
        }
        c.set_mask(Blend::MaskB, "mainleafmask");
        for l in &self.leaves {
            let sw = (l.t * 1.2 + l.ph).sin();
            let p = l.p + vec2(sw * 60., sw * sw * -18.);
            let src = [[430., 728., 470., 768.], [470., 728., 510., 768.], [430., 768., 470., 808.]][l.kind];
            let pts = rot_pts(p, vec2(32., 32.), l.ph + sw * 1.6);
            let a = (l.t * 2.).min(1.) * ((740. - l.p.y) / 60.).min(1.);
            c.quad4(tex, pts, src_pts(src), 91., Blend::MaskB, [[1., 1., 1., a]; 4], pts.map(|q| q / 768.));
        }
        // передняя ветка отодвигается от кнопок, когда к ним подводят мышь
        let k = smooth(self.shift);
        let mv = vec2((t * 1.17).sin() * 4., (t * 0.95).sin() * 3.) + vec2(-8., -12.) * k;
        let sq = vec2((t * 0.87).sin() * 4., (t * 1.3).sin() * 1.5);
        let ang = (t * 1.1).sin() * 0.01 - 0.02 * k;
        let mut p = rot_pts(vec2(9. + 202., 94. + 121.) + mv, vec2(404., 242.), ang);
        p[2] += sq;
        p[3] += sq;
        let tex = c.tid("mainfoliage");
        c.quad(tex, p, src_pts([0., 0., 404., 242.]), -20., Blend::Alpha, WHITE4);
    }
}
