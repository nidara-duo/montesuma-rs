//! Четыре бонус-уровня: меткость, память, реакция, внимание.

use crate::ctx::*;
use crate::form::Form;
use crate::game::*;
use crate::parse::*;
use crate::save::Mini;
use crate::vfx::Vfx;
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

const LAYOUTS: [&[&str]; 6] = [
    &["xxxx", "xxxx", "xxxx"],
    &["xxxxxx", "x.xx.x", "xxxxxx"],
    &[".xxxx.", "xxxxxx", "xx..xx", "xx..xx", "xxxxxx", ".xxxx."],
    &[".xxxx.", "xx..xx", "xx..xx", ".xxxx."],
    &["xxxxx...", ".xx..xx.", ".xx..xx.", "...xxxxx"],
    &["..xxxx..", "xxxxxxxx", "xx....xx", "xxxxxxxx", "..xxxx.."],
];
const EMPTY: u8 = 7;

struct Plate {
    at: Vec2,
    kind: u8,
    /// 0 — закрыта, 1 — открыта.
    open: f32,
    want: bool,
    gone: Option<f32>,
}
struct Star {
    p: Vec2,
    v: Vec2,
    ang: f32,
    spin: f32,
    size: f32,
    t: f32,
}

enum St {
    Intro(Box<Form>),
    Play,
    End(f32),
}
enum Th {
    Reveal(f32),
    Shuffle { left: u32, a: usize, b: usize, t: f32 },
    Guess,
    Result(f32),
}

pub enum MiniEv {
    Menu,
    Done(bool),
}

pub struct MiniGame {
    pub kind: Mini,
    tier: u32,
    st: St,
    form: Form,
    hud: Form,
    vfx: Vfx,
    t: f32,
    left: f32,
    total: f32,
    pub won: bool,
    hits: u32,
    need: u32,
    plates: Vec<Plate>,
    stars: Vec<Star>,
    spawn: f32,
    round: u32,
    first: Option<usize>,
    second: Option<usize>,
    wait: f32,
    blink: Option<(usize, f32)>,
    ia: f32,
    ib: f32,
    th: Th,
    slots: [usize; 3],
    last_sec: i32,
    pub auto: bool,
}

pub fn draw_plate(c: &mut Ctx, kind: u8, open: f32, at: Vec2, s: f32, a: f32, z: f32) {
    let (tex, row) = match kind {
        0..=2 => ("memcaps1", kind),
        3..=5 => ("memcaps2", kind - 3),
        6 => ("memcaps3", 0),
        _ => ("memcaps3", 1),
    };
    let (tex, col, row) = if open < 0.2 {
        ("memcaps3", 0, 2)
    } else if open < 0.45 {
        ("memcaps3", 1, 2)
    } else if open < 0.6 {
        (tex, 0, row)
    } else if open < 0.85 {
        (tex, 1, row)
    } else {
        (tex, 2, row)
    };
    let (x, y) = (col as f32 * 84., row as f32 * 84.);
    c.spr(tex, [x, y, x + 84., y + 84.], at, vec2(84., 84.) * s, 0., z, Blend::Alpha, [1., 1., 1., a]);
}

impl MiniGame {
    pub fn new(c: &mut Ctx, num: u32, kind: Mini, tier: u32) -> MiniGame {
        let (name, i) = match kind {
            Mini::Arcade => ("Arcade", 1),
            Mini::Memory => ("Memory", 2),
            Mini::Blinker => ("Blinker", 3),
            Mini::Thimbles => ("Thimbles", 4),
        };
        let mut form = Form::new(c, name);
        let title = fmt(&c.s("BONUSLEVEL"), &[&num.to_string()]);
        form.text(1, &title);
        let mut intro = Form::new(c, "MsgBox");
        for g in 101..=104 {
            intro.show(g, false);
        }
        intro.text(1, &c.s(&format!("BONUSLEVELHEADER{i}")));
        intro.text(2, &c.s(&format!("TUTORIALBONUSLEVEL{i}")));
        let mut hud = Form::new(c, "Quest");
        for g in [1, 2, 3, 4, 5, 6, 7, 9, 15, 105, 200, 201, 202, 203] {
            hud.show(g, false);
        }
        hud.def.elems.retain(|e| e.group != -1 || e.text.as_deref().unwrap_or("").is_empty());
        if let Some(e) = hud.nth(8, 1) {
            e.hidden = true;
        }
        let (total, need) = match kind {
            Mini::Arcade => (40., if tier == 1 { 58 } else { 62 }),
            Mini::Memory => (150., if tier == 1 { 28 } else { 31 }),
            Mini::Blinker => (90., 12),
            Mini::Thimbles => (0., 8),
        };
        c.sfx("NewLevel");
        let mut m = MiniGame {
            kind,
            tier,
            st: St::Intro(Box::new(intro)),
            form,
            hud,
            vfx: Vfx::default(),
            t: 0.,
            left: total,
            total,
            won: false,
            hits: 0,
            need,
            plates: vec![],
            stars: vec![],
            spawn: 0.,
            round: 1,
            first: None,
            second: None,
            wait: 0.,
            blink: None,
            ia: 0.35,
            ib: 1.,
            th: Th::Reveal(0.),
            slots: [0, 1, 2],
            last_sec: -1,
            auto: false,
        };
        m.start_round(c);
        m
    }

    fn start_round(&mut self, c: &mut Ctx) {
        let cx = ORG.x + 332.;
        match self.kind {
            Mini::Memory => {
                self.form.text(2, &fmt(&c.s("ROUND"), &[&self.round.to_string(), "3"]));
                let l = LAYOUTS[((self.tier - 1) * 3 + self.round - 1) as usize];
                let (w, h) = (l[0].len() as f32, l.len() as f32);
                let mut cells = vec![];
                for (y, r) in l.iter().enumerate() {
                    for (x, ch) in r.bytes().enumerate() {
                        if ch == b'x' {
                            let sx = if w > 7. { 81. } else { 90. };
                            let sy = if h > 5. { 84. } else { 90. };
                            cells.push(vec2(cx + (x as f32 - (w - 1.) / 2.) * sx, 445. + (y as f32 - (h - 1.) / 2.) * sy));
                        }
                    }
                }
                let mut kinds: Vec<u8> = (0..cells.len() / 2).map(|i| (i % 7) as u8).flat_map(|k| [k, k]).collect();
                c.rng.shuffle(&mut kinds);
                self.plates = cells
                    .into_iter()
                    .zip(kinds)
                    .map(|(at, kind)| Plate { at, kind, open: 0., want: false, gone: None })
                    .collect();
                self.first = None;
                self.second = None;
            }
            Mini::Blinker => {
                let mut kinds: Vec<u8> = (0..18).map(|i| if i < 12 { i % 7 } else { EMPTY }).collect();
                c.rng.shuffle(&mut kinds);
                self.plates = (0..18)
                    .map(|i| {
                        let at = vec2(cx + ((i % 6) as f32 - 2.5) * 100., 195. + (i / 6) as f32 * 100.);
                        Plate { at, kind: kinds[i as usize], open: 0., want: false, gone: None }
                    })
                    .collect();
            }
            Mini::Thimbles => {
                self.form.text(2, &fmt(&c.s("ROUND"), &[&self.round.to_string(), "10"]));
                self.form.show(3, false);
                let hot = c.rng.below(3);
                let k = c.rng.below(7) as u8;
                self.plates = (0..3)
                    .map(|i| Plate {
                        at: vec2(cx + (i as f32 - 1.) * 180., 400.),
                        kind: if i == hot { k } else { EMPTY },
                        open: 0.,
                        want: false,
                        gone: None,
                    })
                    .collect();
                self.slots = [0, 1, 2];
                self.first = None;
                self.th = Th::Reveal(0.);
            }
            Mini::Arcade => {}
        }
    }

    fn finish(&mut self, c: &mut Ctx, won: bool) {
        self.won = won;
        self.st = St::End(0.);
        let at = vec2(649., 384.);
        if won {
            c.sfx("BonusStar");
            let m = c.s("BONUSSTAR");
            self.vfx.message(&m, at + vec2(0., 130.), YELLOW4, 1., 3.4);
        } else {
            c.sfx("Bad");
            let m = c.s(match self.kind {
                Mini::Thimbles => "THIMBLESBONUSLEVELFAILED",
                _ => "MEMORYBONUSLEVELFAILED",
            });
            self.vfx.message(&m, at, rgba(255, 140, 100, 255), 0.95, 3.4);
        }
    }
    fn good(&mut self, c: &mut Ctx, at: Vec2) {
        c.sfx_at("GoodClick", at.x);
        self.vfx.burst(c, "starparticle", at, rgba(255, 230, 90, 255), 16, 320., 18., 0.8);
        self.vfx.flash(c, "halo1", at, rgba(255, 255, 160, 255), [50., 180.], 0.4);
    }

    pub fn update(&mut self, c: &mut Ctx) -> Option<MiniEv> {
        let dt = c.dt;
        self.t += dt;
        self.vfx.update(dt);
        if self.hud.update(c) == Some(11) || c.inp.esc {
            return Some(MiniEv::Menu);
        }
        match &mut self.st {
            St::Intro(f) => {
                if f.update(c) == Some(200) || c.inp.enter || c.inp.space || self.auto {
                    self.st = St::Play;
                    c.inp.space = false;
                    if self.kind == Mini::Arcade {
                        let m = c.s("CLICKTHEMALL");
                        self.vfx.message(&m, vec2(649., 384.), YELLOW4, 1.5, 1.5);
                    }
                }
                return None;
            }
            St::End(t) => {
                *t += dt;
                if *t > 3.6 {
                    return Some(MiniEv::Done(self.won));
                }
            }
            St::Play => {
                if self.total > 0. {
                    self.left = (self.left - dt).max(0.);
                    let sec = self.left.ceil() as i32;
                    if sec != self.last_sec && (1..=10).contains(&sec) {
                        c.sfx("Tick");
                    }
                    self.last_sec = sec;
                }
                match self.kind {
                    Mini::Arcade => self.arcade(c),
                    Mini::Memory => self.memory(c),
                    Mini::Blinker => self.blinker(c),
                    Mini::Thimbles => self.thimbles(c),
                }
                if self.total > 0. && self.left <= 0. && matches!(self.st, St::Play) {
                    self.finish(c, false);
                }
            }
        }
        for p in self.plates.iter_mut() {
            let v = dt / 0.28;
            p.open = (p.open + if p.want { v } else { -v }).clamp(0., 1.);
            if let Some(g) = p.gone.as_mut() {
                *g += dt;
            }
        }
        self.plates_cleanup();
        for s in self.stars.iter_mut() {
            s.t += dt;
            s.v.y += 230. * dt;
            s.p += s.v * dt;
            s.ang += s.spin * dt;
        }
        self.stars.retain(|s| s.p.y < 760. && s.p.x > 270. && s.p.x < 1030.);
        None
    }
    fn plates_cleanup(&mut self) {
        // пластины не удаляем, чтобы не сбивать индексы: просто перестаём рисовать
        for p in self.plates.iter_mut() {
            if p.gone.is_some_and(|g| g > 0.4) {
                p.gone = Some(9.);
            }
        }
    }

    fn arcade(&mut self, c: &mut Ctx) {
        self.spawn -= c.dt;
        if self.spawn <= 0. && self.left > 0.5 {
            self.spawn = if self.tier == 1 { 0.4 } else { 0.36 } * c.rng.range(0.7, 1.2);
            let x = c.rng.range(370., 930.);
            let (p, v) = if c.rng.f() < 0.65 {
                (vec2(x, 740.), vec2((649. - x) * c.rng.range(0.1, 0.6), -c.rng.range(430., 560.)))
            } else {
                let l = c.rng.f() < 0.5;
                let vx = c.rng.range(190., 300.);
                (vec2(if l { 290. } else { 1010. }, c.rng.range(280., 520.)), vec2(if l { vx } else { -vx }, -c.rng.range(120., 260.)))
            };
            self.stars.push(Star { p, v, ang: c.rng.f() * 6., spin: c.rng.range(-3., 3.), size: c.rng.range(74., 104.), t: 0. });
        }
        let mut click = c.inp.pressed.then_some(c.inp.m);
        if self.auto && c.rng.f() < 0.08 {
            click = self.stars.first().map(|s| s.p);
        }
        if let Some(m) = click {
            let hit = self
                .stars
                .iter()
                .enumerate()
                .filter(|(_, s)| (s.p - m).length() < s.size * 0.62)
                .min_by(|a, b| (a.1.p - m).length().total_cmp(&(b.1.p - m).length()))
                .map(|x| x.0);
            if let Some(i) = hit {
                let s = self.stars.swap_remove(i);
                self.hits += 1;
                self.good(c, s.p);
                if self.hits >= self.need {
                    self.finish(c, true);
                }
            }
        }
    }

    fn clicked(&self, c: &Ctx) -> Option<usize> {
        if !c.inp.pressed {
            return None;
        }
        self.plates.iter().position(|p| p.gone.is_none() && (p.at - c.inp.m).abs().max_element() < 41.)
    }

    fn memory(&mut self, c: &mut Ctx) {
        if let (Some(a), Some(b)) = (self.first, self.second) {
            if self.plates[b].open >= 1. {
                self.wait += c.dt;
                if self.plates[a].kind == self.plates[b].kind {
                    if self.wait > 0.2 {
                        for i in [a, b] {
                            self.plates[i].gone = Some(0.);
                            let at = self.plates[i].at;
                            self.good(c, at);
                        }
                        self.hits += 1;
                        (self.first, self.second, self.wait) = (None, None, 0.);
                        if self.plates.iter().all(|p| p.gone.is_some()) {
                            if self.round == 3 {
                                self.finish(c, true);
                            } else {
                                self.round += 1;
                                self.start_round(c);
                            }
                        }
                    }
                } else if self.wait > 0.5 {
                    c.sfx("Wrong");
                    self.plates[a].want = false;
                    self.plates[b].want = false;
                    (self.first, self.second, self.wait) = (None, None, 0.);
                }
            }
            return;
        }
        let mut pick = self.clicked(c);
        if self.auto && self.t % 0.2 < c.dt {
            let k = self.first.map(|f| self.plates[f].kind);
            pick = (0..self.plates.len())
                .find(|i| self.plates[*i].gone.is_none() && Some(*i) != self.first && k.is_none_or(|k| k == self.plates[*i].kind));
        }
        if let Some(i) = pick.filter(|i| Some(*i) != self.first) {
            self.plates[i].want = true;
            c.sfx("Select");
            if self.first.is_none() { self.first = Some(i) } else { self.second = Some(i) }
        }
    }

    fn blinker(&mut self, c: &mut Ctx) {
        let press = self.form.update(c) == Some(170) || c.inp.space;
        let shown = self.blink.filter(|(i, _)| self.plates[*i].open > 0.5 && self.plates[*i].kind != EMPTY);
        let press = press || (self.auto && shown.is_some_and(|(i, _)| self.plates[i].open >= 1.));
        if press {
            if let Some((i, _)) = shown {
                let at = self.plates[i].at;
                self.plates[i].gone = Some(0.);
                self.blink = None;
                self.wait = 0.;
                self.hits += 1;
                self.ia *= 0.95;
                self.ib *= 0.98;
                self.good(c, at);
                let m = c.s("CATCH");
                self.vfx.message(&m, vec2(649., 440.), YELLOW4, 1.2, 0.8);
                if self.hits >= self.need {
                    return self.finish(c, true);
                }
            } else {
                c.sfx("Wrong");
                let m = c.s("MISS");
                self.vfx.message(&m, vec2(649., 440.), rgba(255, 120, 100, 255), 1.2, 0.8);
            }
        }
        match self.blink.as_mut() {
            Some((i, t)) => {
                *t += c.dt;
                let (i, t) = (*i, *t);
                if t > self.ib {
                    self.plates[i].want = false;
                }
                if t > self.ib + 0.28 {
                    self.blink = None;
                    self.wait = 0.;
                }
            }
            None => {
                self.wait += c.dt;
                if self.wait > self.ia * c.rng.range(0.6, 1.6) {
                    let chip = c.rng.f() < 0.45;
                    let v: Vec<usize> = (0..self.plates.len())
                        .filter(|i| self.plates[*i].gone.is_none() && (self.plates[*i].kind != EMPTY) == chip)
                        .collect();
                    if !v.is_empty() {
                        let i = v[c.rng.below(v.len())];
                        self.plates[i].want = true;
                        self.blink = Some((i, 0.));
                        c.sfx("Select");
                    }
                }
            }
        }
    }

    fn thimbles(&mut self, c: &mut Ctx) {
        let hot = self.plates.iter().position(|p| p.kind != EMPTY).unwrap_or(0);
        let speed = 0.5 * if self.tier == 1 { 0.95f32 } else { 0.9 }.powi(self.round as i32 - 1);
        let x = |s: usize| ORG.x + 332. + (s as f32 - 1.) * 180.;
        match &mut self.th {
            Th::Reveal(t) => {
                *t += c.dt;
                self.plates[hot].want = *t > 0.3 && *t < 1.4;
                if *t > 2. {
                    let left = if self.tier == 1 { 4 + self.round / 2 } else { 5 + self.round * 2 / 3 };
                    self.th = Th::Shuffle { left, a: 0, b: 1, t: 1. };
                }
            }
            Th::Shuffle { left, a, b, t } => {
                *t += c.dt / speed;
                let pause = 1. + 0.25 * speed / 0.5 / speed * 0.5;
                let k = smooth(*t);
                let (sa, sb) = (self.slots[*a], self.slots[*b]);
                if *t < 1. {
                    let mid = (x(sa) + x(sb)) * 0.5;
                    let r = (x(sb) - x(sa)) * 0.5;
                    let d = vec2(-(k * PI).cos() * r, (k * PI).sin() * r.abs() * 0.55);
                    self.plates[*a].at = vec2(mid + d.x, 400. - d.y);
                    self.plates[*b].at = vec2(mid - d.x, 400. + d.y);
                } else if *t >= pause {
                    self.plates[*a].at = vec2(x(if *left > 0 || *t < 50. { sb } else { sa }), 400.);
                    self.slots.swap(*a, *b);
                    for i in 0..3 {
                        self.plates[i].at = vec2(x(self.slots[i]), 400.);
                    }
                    if *left == 0 {
                        self.th = Th::Guess;
                        self.form.show(3, true);
                        let m = c.s("WHERE");
                        self.vfx.message(&m, vec2(649., 250.), WHITE4, 1.4, 1.2);
                    } else {
                        *left -= 1;
                        *a = c.rng.below(3);
                        *b = (*a + 1 + c.rng.below(2)) % 3;
                        *t = 0.;
                        c.sfx("Drop");
                    }
                } else {
                    self.plates[*a].at = vec2(x(sb), 400.);
                    self.plates[*b].at = vec2(x(sa), 400.);
                }
            }
            Th::Guess => {
                let pick = if self.auto { Some(hot) } else { self.clicked(c) };
                if let Some(i) = pick {
                    self.plates[i].want = true;
                    self.first = Some(i);
                    self.th = Th::Result(0.);
                    self.form.show(3, false);
                    c.sfx("Select");
                }
            }
            Th::Result(t) => {
                let p = *t;
                *t += c.dt;
                let t = *t;
                let ok = self.first == Some(hot);
                if p < 0.35 && t >= 0.35 {
                    if ok {
                        self.hits += 1;
                        let at = self.plates[hot].at;
                        self.good(c, at);
                        let m = c.s("RIGHT");
                        self.vfx.message(&m, vec2(649., 250.), YELLOW4, 1.4, 1.2);
                    } else {
                        c.sfx("Wrong");
                        let m = c.s("MISS");
                        self.vfx.message(&m, vec2(649., 250.), rgba(255, 120, 100, 255), 1.4, 1.2);
                        self.plates[hot].want = true;
                    }
                }
                if t > 1.7 {
                    if self.round >= 10 {
                        let won = self.hits >= self.need;
                        self.finish(c, won);
                    } else {
                        self.round += 1;
                        self.start_round(c);
                    }
                }
            }
        }
    }

    pub fn draw(&self, c: &mut Ctx) {
        draw_field(c, false);
        let f = (self.hits as f32 / self.need as f32).min(1.);
        gem_bar(c, f, 0., self.t);
        let txt = format!("{}/{}", self.hits.min(self.need), self.need);
        c.text(&txt, ORG.x + 536., ORG.y - 28., 116., -8., ts(1, 1., WHITE4, Align::Center));
        sandbox(c, 0., false, self.t);
        self.hud.draw(c);
        if self.total > 0. {
            clock(c, self.left, self.total, self.t);
        }
        draw_totem_stand(c, &[0; 7], None);
        self.form.draw(c);
        let hov = c.inp.m;
        let free = match self.kind {
            Mini::Memory => self.second.is_none(),
            Mini::Thimbles => matches!(self.th, Th::Guess),
            _ => false,
        };
        for p in &self.plates {
            let (mut s, mut a) = (1., 1.);
            if let Some(g) = p.gone {
                if g > 0.4 {
                    continue;
                }
                s = 1. + g;
                a = 1. - g / 0.4;
            }
            if self.kind == Mini::Thimbles {
                s *= 1.5;
            }
            draw_plate(c, p.kind, p.open, p.at, s, a, -4.);
            if free && !p.want && (p.at - hov).abs().max_element() < 41. * s {
                c.spr("memcaps3_l", [0., 168., 84., 252.], p.at, vec2(84., 84.) * s, 0., -4.2, Blend::Add, [1., 1., 0.7, 0.3]);
            }
        }
        for s in &self.stars {
            let a = (s.t * 5.).min(1.);
            c.glow("halo1", s.p, s.size * 2., -s.ang * 0.5, -5.9, [1., 0.9, 0.4, 0.5 * a]);
            c.spr("bigstar", [0., 0., 202., 192.], s.p, vec2(s.size, s.size * 0.95), s.ang, -6., Blend::Alpha, [1., 1., 1., a]);
        }
        if let (St::End(t), true) = (&self.st, self.won) {
            let k = smooth(t / 0.6);
            let at = vec2(649., 384.);
            c.glow("halo1", at, 420. * k, t * 0.8, -61., rgba(255, 255, 128, 220));
            let sz = 180. * k * (1. + 0.05 * (t * TAU).sin());
            c.spr("bigstar", [0., 0., 202., 192.], at, vec2(sz, sz * 0.95), (1. - k) * 5., -62., Blend::Alpha, WHITE4);
        }
        self.vfx.draw(c);
        if let St::Intro(f) = &self.st {
            c.zbase = -500.;
            f.draw(c);
            c.zbase = 0.;
        }
    }
}
