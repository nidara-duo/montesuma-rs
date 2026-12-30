//! Магазин улучшений: 16 предметов, звёзды кнопками «+/−» и перетаскиванием.

use crate::ctx::*;
use crate::form::Form;
use crate::game::{TOTEMS, draw_bonus, totem_sprites};
use crate::parse::*;
use crate::save::*;
use crate::vfx::Vfx;
use macroquad::prelude::*;
use std::f32::consts::TAU;

struct Fly {
    from: Vec2,
    to: Vec2,
    t: f32,
    dur: f32,
}

pub struct Shop {
    form: Form,
    t: f32,
    drag: Option<(Option<usize>, Vec2)>,
    fly: Vec<Fly>,
    vfx: Vfx,
    flash: [f32; 16],
    note: String,
}

pub enum ShopEv {
    Menu,
    Next,
}

fn slots(item: usize) -> usize {
    UNLOCK[item].len()
}
/// Центр n-й звезды на панельке предмета.
fn star_pos(f: &Form, item: usize, n: usize) -> Vec2 {
    let r = f.rect_of(100 + item as i32);
    let d: &[[f32; 2]] =
        if slots(item) == 3 { &[[20., 11.], [41., 17.], [62., 11.]] } else { &[[13., 11.], [31., 17.], [50., 17.], [68., 11.]] };
    let d = d[n.min(d.len() - 1)];
    vec2(r[0] + d[0], r[1] + d[1])
}

impl Shop {
    pub fn new(c: &Ctx, _q: &Quest) -> Shop {
        let mut form = Form::new(c, "Shop");
        form.show(6, false);
        form.show(2, false);
        form.show(4, false);
        form.show(3, false);
        for g in 100..=104 {
            form.show(g, false);
        }
        Shop { form, t: 0., drag: None, fly: vec![], vfx: Vfx::default(), flash: [0.; 16], note: String::new() }
    }

    fn pool_pos(i: usize, n: usize) -> Vec2 {
        let step = (244. / n.max(1) as f32).min(26.);
        vec2(511. + (i as f32 - (n as f32 - 1.) / 2.) * step, 742.)
    }

    fn change(&mut self, c: &mut Ctx, q: &mut Quest, i: usize, up: bool) -> bool {
        let had = q.stars as usize;
        let ok = if up { q.buy(i) } else { q.sell(i) };
        if ok {
            c.sfx("Upgrade");
            let lv = q.upgrades[i] as usize;
            let (pool, slot) = if up {
                (Self::pool_pos(had - 1, had), star_pos(&self.form, i, lv - 1))
            } else {
                (Self::pool_pos(had, had + 1), star_pos(&self.form, i, lv))
            };
            let (from, to) = if up { (pool, slot) } else { (slot, pool) };
            self.fly.push(Fly { from, to, t: 0., dur: ((to - from).length() / 1250.).max(0.15) });
            self.flash[i] = 1.;
        } else {
            c.sfx("Wrong");
        }
        ok
    }

    pub fn update(&mut self, c: &mut Ctx, q: &mut Quest) -> Option<ShopEv> {
        self.t += c.dt;
        self.vfx.update(c.dt);
        for i in 0..16 {
            self.flash[i] = (self.flash[i] - c.dt * 1.5).max(0.);
            let (lv, open) = (q.upgrades[i], tiers_open(i, q.level));
            self.form.id(40 + i as i32, |e| e.disabled = lv >= open || q.stars == 0);
            self.form.id(60 + i as i32, |e| e.disabled = lv == 0);
        }
        for f in self.fly.iter_mut() {
            f.t += c.dt;
            let p = f.from.lerp(f.to, (f.t / f.dur).min(1.));
            self.vfx.burst(c, "spark", p, rgba(255, 255, 127, 200), 1, 60., 12., 0.4);
        }
        self.fly.retain(|f| f.t < f.dur);
        let click = self.form.update(c);
        let m = c.inp.m;
        let item_at = |m: Vec2| {
            (0..16).find(|i| {
                [80, 100, 40, 60].iter().any(|b| inside(m, self.form.rect_of(b + *i as i32)))
            })
        };
        // описание
        let hov = item_at(m);
        self.note = match hov {
            Some(i) => {
                let open = tiers_open(i, q.level);
                let on = |b: i32| inside(m, self.form.rect_of(b + i as i32));
                let lv = q.upgrades[i] as i32;
                let name = ITEMS[i].to_lowercase();
                let get = |k: String| c.shop_txt.get(&k).cloned();
                let sfx = if on(40) && lv < open as i32 { " +" } else if on(60) && lv > 0 { " -" } else { "" };
                if open == 0 {
                    get(format!("{name} -1")).unwrap_or_default()
                } else {
                    get(format!("{name} {lv}{sfx}")).or_else(|| get(format!("{name} {lv}"))).unwrap_or_default()
                }
            }
            None => c.s("SHOPIDDLE"),
        };
        // перетаскивание звёзд
        if c.inp.pressed && click.is_none() && self.form.hover().is_none() {
            let r = self.form.rect_of(32);
            if q.stars > 0 && inside(m, r) {
                self.drag = Some((None, m));
                c.sfx("Select");
            } else if let Some(i) = (0..16).find(|i| q.upgrades[*i] > 0 && inside(m, self.form.rect_of(100 + *i as i32))) {
                self.drag = Some((Some(i), m));
                c.sfx("Select");
            }
        }
        if c.inp.released {
            if let Some((src, _)) = self.drag.take() {
                let dst = item_at(m);
                if src != dst && (src.is_some() || dst.is_some()) {
                    if let Some(s) = src {
                        q.sell(s);
                    }
                    let bought = dst.is_some_and(|d| q.buy(d));
                    if let (Some(s), false, true) = (src, bought, dst.is_some()) {
                        q.buy(s); // не подошло — звезда возвращается на место
                    }
                    let ok = bought || dst.is_none();
                    c.sfx(if ok { "Upgrade" } else { "Wrong" });
                    if let Some(d) = dst.filter(|_| ok) {
                        self.flash[d] = 1.;
                    }
                }
            }
        }
        match click {
            Some(30) => return Some(ShopEv::Menu),
            Some(31) => return Some(ShopEv::Next),
            Some(x @ 40..=55) => {
                self.change(c, q, x as usize - 40, true);
            }
            Some(x @ 60..=75) => {
                self.change(c, q, x as usize - 60, false);
            }
            _ => {}
        }
        if c.inp.esc {
            return Some(ShopEv::Menu);
        }
        None
    }

    pub fn draw(&mut self, c: &mut Ctx, q: &Quest) {
        shop_backdrop(c, self.t, 10.);
        // какие картинки показывать
        let gem = q.upgrades[IT_GEM].min(4) as i32;
        let gem_open = tiers_open(IT_GEM, q.level) > 0;
        for g in 0..=4 {
            self.form.show(100 + g, g == gem);
            let a = if gem_open { 1. } else { 0.5 };
            self.form.group(100 + g, |e| e.color = Some([1., 1., 1., a]));
        }
        for (g, it) in [(400, IT_TIMER), (401, IT_SAND)] {
            let a = if tiers_open(it, q.level) > 0 { 1. } else { 0.5 };
            self.form.group(g, |e| {
                let k = e.color.unwrap_or(WHITE4);
                e.color = Some([k[0], k[1], k[2], a]);
            });
        }
        self.form.show(5, q.upgrades[IT_SAND] > 0);
        self.form.text(1, "");
        for i in 0..6 {
            let open = tiers_open(10 + i, q.level) > 0;
            self.form.show(60 + i as i32, true);
            if let Some(e) = self.form.nth(60 + i as i32, 1) {
                e.hidden = open;
            }
        }
        self.form.draw(c);
        c.text(&self.note, 192., 628., 640., -6., ts(0, 0.92, WHITE4, Align::Center));
        // часы магазина: сектор и стрелка по длительности уровня
        let sec = crate::board::level_time(q.upgrades[IT_TIMER]);
        let a_full = sec / 720. * TAU;
        let o = vec2(315., 332.);
        let tex = c.tid("shopbw");
        let n = 24;
        for i in 0..n {
            let d = |k: i32| Vec2::from_angle(-TAU / 4. - a_full * k as f32 / n as f32);
            let (p, r) = (d(i), d(i + 1));
            let u = vec2(347., 424.);
            c.quad(tex, [o, o + p * 42., o + r * 42., o], [u, u + p * 41., u + r * 41., u], -5., Blend::Alpha, [0.3, 1., 0.3, 0.3]);
        }
        let ang = -a_full;
        let arm = o + Vec2::from_angle(ang).rotate(vec2(0., -17.));
        c.spr("shopmul", [16., 468., 70., 484.], arm, vec2(54., 16.), ang + TAU / 4., -6., Blend::Alpha, WHITE4);
        // тотемы: чёрно-белые, пока не куплены, цветные после покупки
        for col in 0..7u8 {
            let it = TOTEM_ITEM[col as usize];
            let (lv, open) = (q.upgrades[it], tiers_open(it, q.level) > 0);
            let g = |k: &str| c.totem.vec("Shop", &format!("{k}{col}"));
            let (pic, pt, sh) = (g("Pic"), g("PicT"), g("TotemShift"));
            let sz = [pt[2] - pt[0], pt[3] - pt[1]];
            let dst = [pic[0], pic[1], sz[0], sz[1]];
            let hover = inside(c.inp.m, self.form.rect_of(80 + it as i32));
            c.img("shopmul", [pt[0], pt[1], pt[2], pt[3]], [dst[0] + 5., dst[1] + 6., sz[0], sz[1]], -10., Blend::Mul, WHITE4);
            if lv > 0 {
                let tex = format!("{}totemshop", TOTEMS[col as usize]);
                // TotemShift — сдвиг цветной фигуры относительно контура
                let first = c.totem.arr::<5>(TOTEMS[col as usize], &format!("Shop{lv}Sprite0")).unwrap_or([0.; 5]);
                let base = vec2(pic[0] - first[0], pic[1] - first[1]) + vec2(sh[0], sh[1]) + shop_fix(col);
                totem_sprites(c, col, "Shop", lv, &tex, base, 1., -11., WHITE4);
            } else {
                let a = if open { 0.82 } else { 0.35 };
                c.img("shopcolor", [pt[0], pt[1], pt[2], pt[3]], dst, -11., Blend::Alpha, [1., 1., 1., a]);
                if !open {
                    let at = vec2(dst[0] + sz[0] * 0.5, dst[1] + sz[1] * 0.5);
                    c.spr("shopcolor", [452., 184., 488., 240.], at, vec2(54., 84.), 0., -12., Blend::Alpha, [1., 1., 1., 0.55]);
                }
            }
            if hover || self.flash[it] > 0. {
                let k = if hover { 0.7 } else { self.flash[it] };
                c.img("shopbw", [pt[0], pt[1], pt[2], pt[3]], dst, -12.5, Blend::Add, [1., 1., 0.3, k]);
            }
        }
        // бонусы
        for i in 0..6 {
            let it = 10 + i;
            let kind = BONUS_ITEM.iter().position(|b| *b == it).unwrap() as u8;
            let r = self.form.rect_of(80 + it as i32);
            let at = vec2(r[0] + 66., r[1] + 57.);
            if tiers_open(it, q.level) > 0 {
                draw_bonus(c, kind, q.upgrades[it], at, 1.05, 1., self.t, -8.);
            }
            if self.flash[it] > 0. {
                c.glow("halo1", at, 170. * self.flash[it] + 40., self.t, -9.5, [1., 1., 0.5, self.flash[it]]);
            }
        }
        for it in [IT_TIMER, IT_SAND, IT_GEM] {
            if self.flash[it] > 0. {
                let r = self.form.rect_of(80 + it as i32);
                c.glow("halo1", vec2(r[0] + r[2] / 2., r[1] + r[3] / 2.), 260., self.t, -9.5, [1., 1., 0.5, self.flash[it]]);
            }
        }
        // звёзды на предметах
        let star = |c: &mut Ctx, at: Vec2, s: f32, z: f32, a: f32| {
            c.spr("shopctrls1", [170., 197., 194., 223.], at, vec2(24., 26.) * s, 0., z, Blend::Alpha, [1., 1., 1., a]);
        };
        for i in 0..16 {
            let open = tiers_open(i, q.level) as usize;
            for n in 0..slots(i) {
                let at = star_pos(&self.form, i, n);
                if n < q.upgrades[i] as usize {
                    star(c, at, 1., -30., 1.);
                } else if n >= open {
                    c.spr("shopctrls1", [199., 198., 222., 221.], at, vec2(23., 23.), 0., -30., Blend::Alpha, WHITE4);
                } else if q.stars > 0 {
                    let k = 0.5 + 0.5 * (self.t * 4. + n as f32).sin();
                    c.glow("shoppointer", at, 26., 0., -30.5, [1., 1., 0.47, 0.75 * k]);
                }
            }
        }
        // запас звёзд
        let n = q.stars as usize - if matches!(self.drag, Some((None, _))) { 1 } else { 0 };
        for i in 0..n {
            let at = Self::pool_pos(i, n);
            let fr = ((self.t * 9. + i as f32 * 1.3) as usize) % 8;
            let (x, y) = (168. + (fr / 4) as f32 * 42., (fr % 4) as f32 * 42.);
            c.spr("shopctrls2", [x, y, x + 42., y + 42.], at, vec2(38., 38.), 0., -31., Blend::Alpha, WHITE4);
        }
        if q.stars == 0 {
            c.text("Звезд нет", 376., 730., 270., -31., ts(0, 0.85, [1., 1., 1., 0.6], Align::Center));
        }
        for f in &self.fly {
            star(c, f.from.lerp(f.to, smooth(f.t / f.dur)), 1.5, -60., 1.);
        }
        if self.drag.is_some() {
            let m = c.inp.m;
            c.glow("halo1", m, 90., self.t, -59., rgba(255, 255, 127, 180));
            star(c, m, 1.6, -60., 1.);
        }
        self.vfx.draw(c);
    }
}

/// `TotemShift` уже включает поля текстуры; небольшая доводка не нужна никому, кроме явных сдвигов ниже.
fn shop_fix(_col: u8) -> Vec2 {
    Vec2::ZERO
}

/// Тёмно-зелёный узор магазина и витрины трофеев.
pub fn shop_backdrop(c: &mut Ctx, t: f32, z: f32) {
    c.rect([0., 0., W, H], z + 1., Blend::Alpha, rgba(16, 28, 22, 255));
    let tex = c.tid("shopback");
    let (tw, th) = (c.tex[tex].w, c.tex[tex].h);
    let o = vec2(0.0625 * t * tw, -0.038625 * t * th);
    let uv = [vec2(0., 0.), vec2(tw, 0.), vec2(tw, th * 0.75), vec2(0., th * 0.75)].map(|p| p + o);
    c.quad(tex, rect_pts([0., 0., W, H]), uv, z, Blend::Add, [1., 1., 1., 0.75]);
}
