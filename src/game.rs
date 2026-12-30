//! Уровень кампании: ход, каскады, бонусы, тотемы, песочница, HUD и обучение.

use crate::board::*;
use crate::ctx::*;
use crate::form::Form;
use crate::parse::*;
use crate::save::*;
use crate::vfx::{Float, Vfx};
use macroquad::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

pub const ORG: Vec2 = vec2(317.5, 43.5);
pub const CLOCK: Vec2 = vec2(114., 94.);
pub const TOTEMS: [&str; 7] = ["Green", "Yellow", "Red", "Blue", "Orange", "White", "Violet"];
pub const CAP_COLORS: [Rgba; 8] = [
    [0.35, 1., 0.4, 1.],
    [1., 0.9, 0.3, 1.],
    [1., 0.3, 0.3, 1.],
    [0.35, 0.5, 1., 1.],
    [1., 0.6, 0.2, 1.],
    [1., 1., 0.92, 1.],
    [0.85, 0.4, 1., 1.],
    [0.6, 0.85, 0.9, 1.],
];
const GEM_COLORS: [u32; 7] = [0xCA9020, 0x4040D0, 0x30D0D0, 0xD08020, 0x40E040, 0xE02020, 0xE0E0E0];
const SWAP_T: f32 = 0.18;
const POP_T: f32 = 0.2;

pub fn center(p: P) -> Vec2 {
    ORG + vec2(p.0 as f32 + 0.5, p.1 as f32 + 0.5) * CELL
}
fn gem_color(k: u8) -> Rgba {
    let v = GEM_COLORS[k as usize % 7];
    rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)
}

enum Op {
    Paint(P, u8),
    Give(P, Att),
    Unchain(P),
    TakeGem(P),
}

enum Phase {
    Intro(f32),
    Idle,
    Swap { a: P, b: P, t: f32, back: bool },
    Burst { t: f32, end: f32, kills: Vec<(P, f32)>, bon: Vec<(P, u8, u8, f32, u8)> },
    Act { t: f32, end: f32, ops: Vec<(f32, Op)>, hits: Vec<(P, f32)> },
    Fall,
    Mix { t: f32, done: bool },
    Won(f32),
    Lost(f32),
}

struct Ghost {
    tok: Tok,
    at: Vec2,
    t: f32,
}
struct GemFly {
    kind: u8,
    from: Vec2,
    t: f32,
}
struct Fireball {
    a: Vec2,
    b: Vec2,
    t: f32,
    dur: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tut {
    Base,
    Timer,
    Sandbox,
    Hint,
    Gem,
    Wrong,
    Bonus1,
    Bonus2,
    Totem1(u8),
    Totem2(u8),
    Lock,
    Steel,
}
impl Tut {
    fn flag(self) -> usize {
        match self {
            Tut::Base => 0,
            Tut::Gem => 1,
            Tut::Wrong => 2,
            Tut::Bonus1 => 3,
            Tut::Bonus2 => 4,
            Tut::Totem1(_) => 6,
            Tut::Totem2(_) => 7,
            Tut::Lock => 8,
            Tut::Steel => 9,
            Tut::Timer => 10,
            Tut::Sandbox => 11,
            Tut::Hint => 12,
        }
    }
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Ev {
    Menu,
    Won,
    Lost,
}

pub struct Game {
    pub b: Board,
    pub level: u32,
    spec: Spec,
    totem_lvl: [u8; 7],
    bonus_lvl: [u8; 6],
    sand_lvl: u8,
    base_score: i64,
    lives: i32,
    pub s: Snapshot,
    total: f32,
    phase: Phase,
    combo: u32,
    chain_mult: i32,
    drops: Vec<Att>,
    pending_unlock: Vec<P>,
    pending_groups: Vec<Group>,
    bonus_sound: bool,
    acts: VecDeque<(u8, u8)>,
    moves: Vec<(P, P)>,
    pub vfx: Vfx,
    form: Form,
    ghosts: Vec<Ghost>,
    gems_fly: Vec<GemFly>,
    fire: Vec<Fireball>,
    sel: Option<P>,
    drag: Option<(P, Vec2)>,
    hint: Option<((P, P), f32)>,
    idle_t: f32,
    totem_t: f32,
    totem_old: Option<(u8, f32)>,
    lamp: [f32; 3],
    star_fly: Option<f32>,
    gem_flash: f32,
    last_sec: i32,
    tuts: VecDeque<(Tut, Option<P>)>,
    tut: Option<(Tut, Form)>,
    t: f32,
    pub auto: bool,
    auto_t: f32,
    /// Пауза автопилота перед ходом, с.
    pub pace: f32,
}

fn combo_color(i: usize) -> Rgba {
    [rgba(160, 160, 255, 255), rgba(160, 255, 160, 255), rgba(255, 255, 160, 255), rgba(255, 160, 160, 255)][i.min(3)]
}

impl Game {
    pub fn new(c: &mut Ctx, q: &Quest, set: &Settings) -> Game {
        let level = q.level;
        let totem_lvl = [0u8, 1, 2, 3, 4, 5, 6].map(|k| q.totem(k));
        let bonus_lvl = q.bonus_levels();
        let first_totem = set.tutorial && !set.seen[6] && totem_lvl.iter().any(|l| *l > 0);
        let dir = c.root.join("Data/Lvl");
        let own = dir.join(format!("l{level}.lvl"));
        let file = if own.exists() {
            own
        } else if first_totem {
            dir.join("Totem.lvl")
        } else {
            Default::default()
        };
        let mut l = if file.as_os_str().is_empty() { LvlDef::default() } else { parse_lvl(&read_text(&file)) };
        if !dir.join(format!("l{level}.lvl")).exists() {
            l.gems_count = None; // раскладка Totem.lvl не меняет цель уровня
        }
        let spec = Spec::new(level, q.hard, q.upgrades[IT_GEM], &l);
        let total = eased_time(level_time(q.upgrades[IT_TIMER]), q.ease);
        let resumed = q.active.is_some();
        let s = match &q.active {
            Some(a) => (**a).clone(),
            None => Snapshot {
                board: Board::generate(&spec, &l, &bonus_lvl, &mut c.rng),
                time_left: total,
                elapsed: 0.,
                gems: 0,
                sand: 0.,
                frenzy: 0.,
                dust: 0.,
                stars: 0,
                totem: None,
                streak: 0,
                shuffles: 2,
                hint_used: false,
                adviser: 0.,
                steel_off: false,
                score: 0,
                max_combo: 0,
                killed: 0,
                totems: 0,
                bonuses: 0,
            },
        };
        let mut b = s.board.clone();
        for (x, y) in Board::cells() {
            if let Some(t) = b.at_mut((x, y)) {
                t.y = -760. - (7 - y) as f32 * 26. - c.rng.range(0., 40.);
                t.vy = 0.;
            }
        }
        let mut form = Form::new(c, "Quest");
        for g in [3, 4, 5, 7, 9, 15, 105, 201, 202, 203] {
            form.show(g, false);
        }
        if let Some(e) = form.nth(8, 1) {
            e.hidden = true;
        }
        if !resumed {
            c.sfx("NewLevel");
        }
        let (e, n) = episode_of(level);
        let mut g = Game {
            b,
            level,
            spec,
            totem_lvl,
            bonus_lvl,
            sand_lvl: q.upgrades[IT_SAND],
            base_score: q.score,
            lives: q.lives,
            total,
            phase: Phase::Intro(0.),
            combo: 0,
            chain_mult: 1,
            drops: vec![],
            pending_unlock: vec![],
            pending_groups: vec![],
            bonus_sound: false,
            acts: VecDeque::new(),
            moves: vec![],
            vfx: Vfx::default(),
            form,
            ghosts: vec![],
            gems_fly: vec![],
            fire: vec![],
            sel: None,
            drag: None,
            hint: None,
            idle_t: 0.,
            totem_t: 0.,
            totem_old: None,
            lamp: [0.; 3],
            star_fly: None,
            gem_flash: 0.,
            last_sec: -1,
            tuts: VecDeque::new(),
            tut: None,
            t: 0.,
            auto: false,
            auto_t: 0.,
            pace: std::env::var("MONT_PACE").ok().and_then(|s| s.parse().ok()).unwrap_or(0.05),
            s,
        };
        let title = fmt(&c.s("QUESTLEVEL"), &[&e.to_string(), &n.to_string()]);
        g.vfx.message(&title, vec2(649., 340.), YELLOW4, 1.7, 2.2);
        let goal = format!("Соберите кристаллов: {}", g.spec.gems_required.saturating_sub(g.s.gems));
        g.vfx.message(&goal, vec2(649., 410.), WHITE4, 0.8, 2.2);
        if set.tutorial {
            if !set.seen[0] && level == 1 {
                for t in [Tut::Base, Tut::Gem, Tut::Timer, Tut::Sandbox, Tut::Hint] {
                    g.tuts.push_back((t, None));
                }
            } else if first_totem {
                let k = (0..7).rev().find(|k| totem_lvl[*k] > 0).unwrap_or(0) as u8;
                g.tuts.push_back((Tut::Totem1(k), None));
            }
        }
        g
    }

    pub fn snapshot(&self) -> Option<Box<Snapshot>> {
        if matches!(self.phase, Phase::Won(_) | Phase::Lost(_)) {
            return None;
        }
        let mut s = self.s.clone();
        s.board = self.b.clone();
        s.gems += self.gems_fly.len() as u32;
        // сохраняем только целое поле: дыры от незаконченного взрыва дозаполняем
        let spec = &self.spec;
        let mut r = Rng(0x9E3779B97F4A7C15 ^ (self.t * 1000.) as u64);
        s.board.collapse(|_| Tok::new(spec.colors[r.below(spec.colors.len())]));
        for row in s.board.c.iter_mut() {
            for t in row.iter_mut().flatten() {
                (t.y, t.vy) = (0., 0.);
            }
        }
        while let Some(g) = s.board.matches().into_iter().next() {
            // готовый ряд в сохранении превратился бы в пустой каскад
            let p = g.cells[g.cells.len() / 2];
            let k = spec.colors[r.below(spec.colors.len())];
            s.board.at_mut(p).unwrap().kind = k;
        }
        Some(Box::new(s))
    }
    fn collected(&self) -> u32 {
        self.s.gems + self.gems_fly.len() as u32
    }
    pub fn debug_win(&mut self) {
        self.s.gems = self.spec.gems_required;
        self.phase = Phase::Idle;
    }
    pub fn debug_time(&mut self, t: f32) {
        self.s.time_left = t;
    }
    pub fn debug_frenzy(&mut self) {
        self.s.sand = 1.;
    }
    pub fn debug_totem(&mut self, k: u8, streak: u8) {
        self.s.totem = Some(k);
        self.s.streak = streak;
        self.acts.push_back((k, streak));
        self.phase = Phase::Fall;
    }
    pub fn debug_bonuses(&mut self, lvl: u8) {
        for k in 0..6u8 {
            self.b.at_mut((k as usize + 1, 3)).unwrap().att = Att::Bonus(k, lvl);
        }
        self.b.at_mut((0, 6)).unwrap().lock = 1;
        self.b.at_mut((1, 6)).unwrap().lock = 2;
        *self.b.at_mut((2, 6)).unwrap() = Tok::new(STEEL);
    }
    pub fn debug_blast(&mut self, k: u8) {
        self.start_burst(vec![], vec![((k as usize + 1, 3), 0.)], None);
    }
    pub fn idle(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }

    // ------------------------------------------------------------- логика

    fn add_score(&mut self, c: &mut Ctx, n: i64) {
        let before = (self.base_score + self.s.score) / 200_000;
        self.s.score += n;
        if (self.base_score + self.s.score) / 200_000 > before {
            c.sfx("AddLife");
            self.vfx.message("ДОПОЛНИТЕЛЬНАЯ\nЖИЗНЬ!", vec2(649., 520.), rgba(255, 160, 160, 255), 1., 2.);
        }
    }
    fn start_frenzy(&mut self, c: &mut Ctx, q: &mut Quest) {
        self.s.frenzy = 10. + 5. * self.sand_lvl as f32;
        self.s.sand = 0.;
        q.frenzies += 1;
        c.sfx("ScoreFrenzy");
        let m = c.s("SCOREFRENZY");
        self.vfx.message(&m, vec2(649., 384.), rgba(255, 255, 80, 255), 1.4, 2.);
        self.vfx.flash(c, "halo1", vec2(649., 384.), rgba(255, 220, 90, 200), [200., 900.], 0.9);
    }
    fn dust(&mut self, c: &mut Ctx, q: &Quest, n: f32) {
        self.s.dust += n * star_dust(self.s.stars, q.hard);
        if self.s.dust >= 1. {
            self.s.dust -= 1.;
            self.s.stars += 1;
            self.star_fly = Some(0.);
            c.sfx("BonusStar");
        }
    }
    fn add_time(&mut self, c: &mut Ctx, sec: f32, from: Vec2) {
        self.s.time_left += sec;
        let text = format!("+{}", fmt(&c.s("SEC"), &[&(sec as i32).to_string()]));
        self.vfx.floats.push(Float {
            text,
            pos: from,
            vel: (CLOCK + vec2(20., 0.) - from) / 0.9,
            t: 0.,
            life: 0.9,
            fade: 0.2,
            font: 2,
            size: 1.,
            color: rgba(73, 246, 8, 255),
            swell: 1.4,
            pulse: false,
            z: -70.,
        });
        let src = c.full("twirl");
        self.vfx.parts.push(crate::vfx::Part {
            tex: "twirl",
            src,
            pos: from,
            vel: (CLOCK - from) / 0.9,
            grav: 0.,
            drag: 0.,
            size: [110., 90.],
            ang: 0.,
            spin: -9.,
            color: rgba(73, 246, 8, 230),
            t: 0.,
            life: 1.2,
            z: -60.,
            blend: Blend::Add,
        });
        c.sfx("TimeAdd");
    }

    fn start_burst(&mut self, rows: Vec<P>, hits: Vec<(P, f32)>, groups: Option<Vec<Group>>) {
        // rng для «солидарности» — от времени: логика поля не зависит от окна
        let mut r = Rng(((self.t * 1e4) as u64) << 8 | 77);
        let bl = self.b.blast(&rows, &hits, &mut r);
        let end = bl.kills.iter().map(|k| k.1).fold(0., f32::max) + POP_T;
        for p in &bl.unlocked {
            if let Some(t) = self.b.at_mut(*p) {
                t.lock -= 1;
            }
        }
        self.pending_unlock = bl.unlocked;
        self.pending_groups = groups.unwrap_or_default();
        self.phase = Phase::Burst { t: -1., end, kills: bl.kills, bon: bl.bonuses };
    }

    /// Начало шага разрушения: очки, песок, комбо, тотемы.
    fn score_step(&mut self, c: &mut Ctx, q: &mut Quest, kills: usize, bon: &[(P, u8, u8, f32, u8)]) {
        let groups = std::mem::take(&mut self.pending_groups);
        for p in std::mem::take(&mut self.pending_unlock) {
            c.sfx("ChainOut");
            self.vfx.burst(c, "spark", center(p), rgba(200, 220, 255, 255), 14, 220., 9., 0.6);
        }
        self.s.killed += kills as u32;
        self.s.bonuses += bon.len() as u32;
        self.chain_mult = bon.iter().filter(|b| b.1 == SCORE).map(|b| score_mult(b.2)).product::<i32>().min(1000);
        let fr = self.s.frenzy > 0.;
        let own: usize = groups.iter().map(|g| g.cells.len()).sum();
        let extra = kills.saturating_sub(own) as i32;
        if groups.is_empty() {
            let n = match_score(0, 0, kills as i32, fr, self.chain_mult);
            if n > 0 {
                self.add_score(c, n as i64);
                self.vfx.score(vec2(649., 330.), n, 4);
            }
            if !fr {
                self.s.sand += sand_delta(0, 0, kills as i32, 0);
            }
            return;
        }
        self.combo += 1;
        self.s.max_combo = self.s.max_combo.max(self.combo);
        if self.combo >= 2 {
            c.sfx(&format!("Combo{}", self.combo.min(7)));
        }
        if let Some(i) = combo_message(self.spec.colors.len(), self.combo) {
            let m = c.s(&format!("COMBO{}", i + 1));
            self.vfx.message(&m, vec2(649., 240.), combo_color(i), 1.25, 1.5);
        }
        let mut order: Vec<usize> = (0..groups.len()).collect();
        order.sort_by_key(|i| Some(groups[*i].color) != self.s.totem);
        for (n, &i) in order.iter().enumerate() {
            let g = &groups[i];
            let len = g.cells.len() as i32;
            let (ex, bn) = if n == 0 { (extra, bon.len() as i32) } else { (0, 0) };
            let pts = match_score(len, self.combo as i32, ex, fr, self.chain_mult);
            self.add_score(c, pts as i64);
            let mid = g.cells.iter().map(|p| center(*p)).sum::<Vec2>() / len as f32;
            self.vfx.score(mid, pts, len + self.combo as i32 - 4 + ex);
            if fr {
                self.dust(c, q, 1.5);
            } else {
                self.s.sand += sand_delta(len, self.combo as i32, ex, bn);
            }
            if len >= 4 {
                let k = if len == 4 { common_bonus(&mut c.rng) } else { super_bonus(&mut c.rng) };
                self.drops.push(Att::Bonus(k, self.bonus_lvl[k as usize]));
            }
            self.totem_step(c, g.color);
        }
    }

    fn totem_step(&mut self, c: &mut Ctx, col: u8) {
        if self.s.totem.is_some() && self.s.totem != Some(col) {
            self.totem_old = self.s.totem.map(|t| (t, 0.));
        }
        if self.totem_lvl[col as usize] == 0 {
            self.s.totem = None;
            self.s.streak = 0;
        } else if self.s.totem != Some(col) {
            self.s.totem = Some(col);
            self.s.streak = 1;
            self.totem_t = 0.;
            self.lamp = [0.; 3];
            c.sfx_at("TotemEye", 138.);
        } else {
            self.s.streak = (self.s.streak + 1).min(3);
            self.lamp[self.s.streak as usize - 1] = 0.;
            c.sfx_at("TotemEye", 138.);
            self.acts.push_back((col, self.s.streak));
        }
    }

    fn act(&mut self, c: &mut Ctx, q: &mut Quest, col: u8, streak: u8) {
        let lvl = self.totem_lvl[col as usize].max(1);
        let top = streak >= 3;
        let from = vec2(138., 588.);
        self.s.totems += 1;
        self.vfx.flash(c, "halo1", from, fade(CAP_COLORS[col as usize], 0.8), [120., 420.], 0.7);
        let mut ops: Vec<(f32, Op)> = vec![];
        let mut hits = vec![];
        let mut end = 0.7;
        let mut plain = self.b.find(|t| t.free() && t.att == Att::None);
        c.rng.shuffle(&mut plain);
        match col {
            0 => {
                c.sfx("TotemGreen1");
                for (i, p) in self.b.find(|t| t.att == Att::Gem).into_iter().enumerate() {
                    ops.push((0.15 + i as f32 * 0.05, Op::TakeGem(p)));
                }
                if lvl >= 3 {
                    for p in self.b.find(|t| t.lock > 0) {
                        ops.push((0.5, Op::Unchain(p)));
                    }
                }
                let n = match (lvl, top) {
                    (1, _) => 0,
                    (2, _) => 5,
                    (3, false) => 6,
                    (3, true) => 8,
                    (_, false) => 10,
                    _ => 12,
                };
                let need = self.spec.gems_required.saturating_sub(self.collected() + self.b.gems());
                for (i, p) in plain.into_iter().take(n.min(need as usize)).enumerate() {
                    let d = 0.8 + i as f32 * 0.08;
                    self.vfx.bolt(c, from, center(p), rgba(160, 255, 160, 255), 26., 0.35, d - 0.1);
                    ops.push((d, Op::Give(p, Att::Gem)));
                    end = d + 0.3;
                }
            }
            1 => {
                c.sfx("TotemYellow1");
                let n = (lvl as i64 + streak as i64 - 1) * 500;
                self.add_score(c, n);
                self.vfx.message(&spaced(n), vec2(138., 520.), rgba(255, 230, 80, 255), 1.3, 1.4);
                self.vfx.burst(c, "starparticle", from, rgba(255, 220, 60, 255), 40, 420., 18., 1.1);
                if lvl >= 2 {
                    c.sfx("TotemYellow2");
                    self.start_frenzy(c, q);
                    self.dust(c, q, 8.);
                }
            }
            2 => {
                c.sfx("TotemRed1");
                let (big, small) = match (lvl, top) {
                    (1, _) => (0, 2),
                    (2, _) => (0, 4),
                    (3, false) => (2, 2),
                    _ => (4, 0),
                };
                for i in 0..big + small {
                    let (cx, cy) = (c.rng.below(7), c.rng.below(7));
                    let pt = vec2(38. + (i % 2) as f32 * 186., if i < 2 { 153. } else { 60. });
                    let a = vec2(10., 460.) + pt;
                    let d0 = i as f32 * 0.12;
                    let (b, cells) = if i < big {
                        (center((cx, cy)), Board::tnt_cells((cx, cy), 1.1))
                    } else {
                        let q4 = vec![(cx, cy), (cx + 1, cy), (cx, cy + 1), (cx + 1, cy + 1)];
                        (center((cx, cy)) + vec2(CELL, CELL) * 0.5, q4)
                    };
                    let dur = (b - a).length() / 1200.;
                    self.fire.push(Fireball { a, b, t: -d0, dur });
                    hits.extend(cells.into_iter().map(|p| (p, d0 + dur)));
                }
                end = 0.02;
            }
            3 => {
                c.sfx("TotemBlue1");
                let steel = self.b.find(|t| t.kind == STEEL);
                for p in &steel {
                    self.vfx.bolt(c, from, center(*p), rgba(255, 235, 131, 255), 40., 0.45, 0.2);
                    hits.push((*p, 0.));
                    if lvl >= 3 {
                        hits.extend(neighbors(*p).into_iter().map(|n| (n, 0.12)));
                    }
                }
                if lvl >= 3 && !steel.is_empty() {
                    c.sfx("TotemBlue2");
                }
                if lvl >= 2 && top && !self.s.steel_off {
                    self.s.steel_off = true;
                    c.sfx("TotemBlue3");
                    self.vfx.message("ЗАЩИТА ОТ СТАЛИ!", vec2(649., 300.), rgba(180, 230, 255, 255), 1., 1.8);
                }
                end = 0.35;
            }
            4 => {
                c.sfx("TotemOrange");
                let sec = match (lvl, top) {
                    (1, _) => 30.,
                    (2, _) | (3, false) => 45.,
                    (3, true) | (4, false) => 60.,
                    _ => 90.,
                };
                self.add_time(c, sec, from);
            }
            5 => {
                c.sfx("TotemWhite1");
                let n = [[6, 9, 10, 11], [6, 9, 12, 15]][top as usize][lvl.min(4) as usize - 1];
                let k = self.spec.colors[c.rng.below(self.spec.colors.len())];
                let mut all = self.b.find(|t| t.kind != STEEL && t.kind != k);
                c.rng.shuffle(&mut all);
                for (i, p) in all.into_iter().take(n).enumerate() {
                    let d = 0.35 + i as f32 * 0.06;
                    self.vfx.bolt(c, from, center(p), CAP_COLORS[k as usize], 18., 0.3, d - 0.2);
                    ops.push((d, Op::Paint(p, k)));
                    end = d + 0.3;
                }
            }
            _ => {
                c.sfx("TotemViolet");
                let (com, sup) = match (lvl, top) {
                    (1, _) => (1, 0),
                    (2, _) | (3, false) => (2, 0),
                    _ => (1, 1),
                };
                for (i, p) in plain.into_iter().take(com + sup).enumerate() {
                    let k = if i < com { common_bonus(&mut c.rng) } else { super_bonus(&mut c.rng) };
                    let d = 0.4 + i as f32 * 0.25;
                    self.vfx.bolt(c, from, center(p), rgba(220, 120, 255, 255), 40., 0.4, d - 0.25);
                    ops.push((d, Op::Give(p, Att::Bonus(k, self.bonus_lvl[k as usize]))));
                    end = d + 0.35;
                }
            }
        }
        self.phase = Phase::Act { t: 0., end, ops, hits };
    }

    fn apply(&mut self, c: &mut Ctx, op: Op) {
        match op {
            Op::Paint(p, k) => {
                if let Some(t) = self.b.at_mut(p) {
                    t.kind = k;
                    c.sfx_at("TotemWhite2", center(p).x);
                    self.vfx.burst(c, "spark", center(p), CAP_COLORS[k as usize], 12, 200., 12., 0.5);
                    self.vfx.flash(c, "halo1", center(p), fade(CAP_COLORS[k as usize], 0.8), [30., 120.], 0.35);
                }
            }
            Op::Give(p, a) => {
                if let Some(t) = self.b.at_mut(p) {
                    t.att = a;
                    c.sfx(if a == Att::Gem { "TotemGreen2" } else { "BonusDrop" });
                    self.vfx.flash(c, "halo1", center(p), rgba(255, 255, 200, 220), [30., 150.], 0.45);
                }
            }
            Op::Unchain(p) => {
                if let Some(t) = self.b.at_mut(p) {
                    t.lock = 0;
                    c.sfx("ChainOut");
                    self.vfx.burst(c, "spark", center(p), rgba(200, 220, 255, 255), 14, 220., 9., 0.6);
                }
            }
            Op::TakeGem(p) => {
                if let Some(t) = self.b.at_mut(p) {
                    t.att = Att::None;
                    let k = t.kind;
                    self.fly_gem(c, k, center(p));
                }
            }
        }
    }
    fn fly_gem(&mut self, c: &mut Ctx, kind: u8, from: Vec2) {
        c.sfx("GemOut");
        self.gems_fly.push(GemFly { kind, from, t: 0. });
        self.vfx.flash(c, "halo1", from, fade(gem_color(kind), 0.8), [128., 40.], 0.4);
    }

    fn kill(&mut self, c: &mut Ctx, p: P) {
        let Some(t) = self.b.c[p.1][p.0].take() else { return };
        let at = center(p);
        self.ghosts.push(Ghost { tok: Tok { att: Att::None, lock: 0, y: 0., ..t }, at, t: 0. });
        if t.kind == STEEL {
            c.sfx("TerminatorSteel");
        } else {
            let i = c.rng.below(3);
            c.sfx(&format!("Terminator{i}"));
        }
        if t.lock > 0 {
            c.sfx("ChainOut_s");
        }
        let col = CAP_COLORS[t.kind as usize];
        self.vfx.burst(c, "spark", at, col, 8, 190., 11., 0.55);
        if self.s.frenzy > 0. {
            self.vfx.burst(c, "starparticle", at, rgba(255, 230, 90, 255), 3, 240., 14., 0.7);
        } else if c.hq || c.rng.f() < 0.5 {
            // песчинка летит в песочницу
            let to = vec2(c.rng.range(345., 955.), 735.);
            self.vfx.puff(c, "sand", at, (to - at) / 0.7, 0., rgba(247, 217, 107, 170), [16., 10.], 0.75, Blend::Alpha);
        }
        if t.att == Att::Gem {
            self.fly_gem(c, t.kind, at);
        }
    }

    fn fire_bonus(&mut self, c: &mut Ctx, (p, k, lvl, _, kind): (P, u8, u8, f32, u8)) {
        let at = center(p);
        c.sfx("BonusClick");
        match k {
            TNT => {
                c.sfx("TNT");
                c.sfx("Explode");
                let r = [2.6, 3.5, 4.2, 5.3][lvl.min(3) as usize] * CELL;
                self.vfx.flash(c, "ring", at, rgba(255, 255, 128, 255), [40., r], 0.35);
                self.vfx.flash(c, "halo1", at, rgba(255, 128, 128, 255), [r * 1.5, r * 0.5], 0.5);
                self.vfx.burst(c, "spark", at, rgba(255, 200, 100, 255), 25, 420., 12., 0.7);
                self.explosion(c, at, r * 0.25);
            }
            TIME => {
                c.sfx_at("Clock", at.x);
                self.add_time(c, 10. + 5. * lvl as f32, at);
            }
            FLASH => {
                c.sfx("Flash");
                for &(dx, dy) in flash_dirs(lvl) {
                    let mut e = at;
                    while dx != 0 && (ORG.x..ORG.x + 664.).contains(&e.x) || dy != 0 && (ORG.y..ORG.y + 664.).contains(&e.y) {
                        e += vec2(dx as f32, dy as f32) * 20.;
                    }
                    self.vfx.bolt(c, at, e, rgba(190, 210, 255, 255), 64., 0.5, 0.);
                }
                self.vfx.flash(c, "halo1", at, rgba(200, 220, 255, 255), [60., 200.], 0.5);
            }
            ADVISER => {
                c.sfx("AdviserAct");
                self.s.adviser = self.s.adviser.max(0.) + 15. + 5. * lvl as f32;
                self.vfx.flash(c, "halo1", at, rgba(255, 255, 80, 255), [60., 260.], 0.7);
                self.vfx.flash(c, "halo1", vec2(160., 352.), rgba(255, 255, 80, 200), [60., 260.], 0.9);
            }
            SCORE => {
                c.sfx("Multiplier");
                self.vfx.message(&format!("x{}", score_mult(lvl)), at, rgba(255, 255, 80, 255), 1.8, 1.3);
                self.vfx.burst(c, "starparticle", at, rgba(80, 255, 80, 255), 24, 400., 16., 0.9);
            }
            _ => {
                c.sfx("Solidarity");
                self.vfx.flash(c, "ring", at, WHITE4, [48., 300.], 0.8);
                for q in self.b.find(|t| t.kind == kind || (lvl >= 2 && t.kind == STEEL)) {
                    self.vfx.bolt(c, at, center(q), rgba(255, 200, 200, 255), 40., 0.45, 0.08);
                }
            }
        }
    }
    fn explosion(&mut self, c: &mut Ctx, at: Vec2, r: f32) {
        for i in 0..if c.hq { 12 } else { 6 } {
            let v = Vec2::from_angle(c.rng.range(0., TAU)) * c.rng.range(20., 60. + r);
            let col = if i % 3 == 0 { rgba(255, 220, 120, 230) } else { rgba(255, 120, 40, 230) };
            self.vfx.puff(c, "firecloud", at + v * 0.2, v, -40., col, [r.max(30.), r * 1.8 + 30.], 0.6, Blend::Add);
        }
    }

    fn refill(&mut self) {
        let (on, spec) = (self.collected(), self.spec.clone());
        let steel_off = self.s.steel_off;
        let mut r = Rng(((self.t * 1e4) as u64) << 9 | 1 | (self.s.killed as u64) << 32);
        for _ in 0..4 {
            r.next();
        }
        let fresh = self.b.collapse(|b| {
            if !steel_off && r.f() < spec.steel.0 && b.count(|t| t.kind == STEEL) < spec.steel.1 {
                return Tok::new(STEEL);
            }
            let mut t = Tok::new(spec.colors[r.below(spec.colors.len())]);
            let gems = b.gems();
            if gems + on < spec.gems_required && gems < spec.max_gems && r.f() < 0.33334 {
                t.att = Att::Gem;
            }
            if r.f() < spec.lock.0 && b.count(|t| t.lock > 0) < spec.lock.1 {
                t.lock = 1;
            }
            t
        });
        for d in std::mem::take(&mut self.drops) {
            let free: Vec<P> =
                fresh.iter().copied().filter(|p| self.b.at(*p).is_some_and(|t| t.kind != STEEL && t.att == Att::None)).collect();
            if !free.is_empty() {
                let p = free[r.below(free.len())];
                self.b.at_mut(p).unwrap().att = d;
                self.bonus_sound = true;
            }
        }
        self.phase = Phase::Fall;
    }

    /// Поле успокоилось: новые ряды, тотемы, победа, поражение, тупик или ожидание хода.
    fn settle(&mut self, c: &mut Ctx, q: &mut Quest) {
        if let Some((k, s)) = self.acts.pop_front() {
            return self.act(c, q, k, s);
        }
        let g = self.b.matches();
        if !g.is_empty() {
            let rows = g.iter().flat_map(|g| g.cells.clone()).collect();
            return self.start_burst(rows, vec![], Some(g));
        }
        self.combo = 0;
        self.phase = Phase::Idle;
        self.idle_t = 0.;
        if self.collected() >= self.spec.gems_required {
            return;
        }
        self.moves = self.b.moves();
        if self.moves.is_empty() {
            let m = c.s("NOMOVES");
            self.vfx.message(&m, vec2(649., 384.), WHITE4, 1.5, 1.6);
            self.mix(c);
        }
    }
    fn mix(&mut self, c: &mut Ctx) {
        c.sfx("Solidarity");
        self.sel = None;
        self.hint = None;
        self.phase = Phase::Mix { t: 0., done: false };
    }

    fn try_swap(&mut self, c: &mut Ctx, a: P, b: P) {
        self.sel = None;
        self.drag = None;
        self.hint = None;
        self.idle_t = 0.;
        if !self.b.can_swap(a, b) {
            c.sfx("SelectSteel");
            return;
        }
        let ok = self.b.is_move(a, b);
        self.phase = Phase::Swap { a, b, t: 0., back: !ok };
    }

    fn cell_at(m: Vec2) -> Option<P> {
        let p = (m - ORG) / CELL;
        (p.x >= 0. && p.y >= 0. && p.x < 8. && p.y < 8.).then_some((p.x as usize, p.y as usize))
    }

    fn input(&mut self, c: &mut Ctx) {
        let m = c.inp.m;
        if c.inp.pressed {
            if let Some(p) = Self::cell_at(m) {
                self.idle_t = 0.;
                match self.b.at(p) {
                    Some(t) if t.free() => {
                        let near = self.sel.is_some_and(|s| neighbors(s).contains(&p));
                        if near {
                            let s = self.sel.unwrap();
                            return self.try_swap(c, s, p);
                        }
                        self.drag = Some((p, m));
                        self.sel = if self.sel == Some(p) { None } else { Some(p) };
                        c.sfx("Select");
                    }
                    Some(_) => {
                        self.sel = None;
                        c.sfx("SelectSteel");
                    }
                    None => {}
                }
            }
        }
        if !c.inp.down {
            self.drag = None;
        }
        if let Some((p, from)) = self.drag {
            let d = m - from;
            if d.x.abs().max(d.y.abs()) > CELL * 0.35 {
                let (dx, dy) = if d.x.abs() > d.y.abs() { (d.x.signum() as i32, 0) } else { (0, d.y.signum() as i32) };
                let n = (p.0 as i32 + dx, p.1 as i32 + dy);
                self.drag = None;
                if (0..8).contains(&n.0) && (0..8).contains(&n.1) {
                    self.try_swap(c, p, (n.0 as usize, n.1 as usize));
                }
            }
        }
    }

    // ------------------------------------------------------------- обучение

    fn watch_tutorials(&mut self, set: &mut Settings) {
        if !set.tutorial || self.tut.is_some() || !self.tuts.is_empty() {
            return;
        }
        let mut push = |t: Tut, p: Option<P>| {
            if !set.seen[t.flag()] && self.tuts.is_empty() {
                self.tuts.push_back((t, p));
            }
        };
        if self.level > 1 || set.seen[0] {
            if let Some(p) = self.b.find(|t| t.att == Att::Gem).first() {
                push(Tut::Gem, Some(*p));
            }
        }
        if let Some(p) = self.b.find(|t| t.lock > 0).first() {
            push(Tut::Lock, Some(*p));
        }
        if let Some(p) = self.b.find(|t| t.kind == STEEL).first() {
            push(Tut::Steel, Some(*p));
        }
        if let Some(p) = self.b.find(|t| matches!(t.att, Att::Bonus(..))).first() {
            push(Tut::Bonus2, Some(*p));
        }
        if self.level >= 2 {
            push(Tut::Bonus1, None);
        }
        if let (Some(k), 1) = (self.s.totem, self.s.streak) {
            push(Tut::Totem2(k), None);
        }
    }
    fn open_tutorial(&mut self, c: &mut Ctx, set: &mut Settings) {
        let Some((t, cell)) = self.tuts.pop_front() else { return };
        if set.seen[t.flag()] || !set.tutorial {
            return;
        }
        set.seen[t.flag()] = true;
        let mut f = Form::new(c, "Tutorial");
        f.def.elems.iter_mut().for_each(|e| e.hidden = true);
        let col = |c: &Ctx, k: u8| c.s(&format!("COLOR{k}"));
        let text = match t {
            Tut::Base => c.s("TUTORIALBASE"),
            Tut::Gem => c.s("TUTORIALGEM"),
            Tut::Wrong => c.s("TUTORIALWRONG"),
            Tut::Bonus1 => c.s("TUTORIALBONUS1"),
            Tut::Bonus2 => c.s("TUTORIALBONUS2"),
            Tut::Totem1(k) => {
                // в исходной строке «(в данном случае %s)» нужен родительный падеж — он и подставляется
                fmt(&c.s("TUTORIALTOTEM1"), &[&col(c, k)])
            }
            Tut::Totem2(k) => fmt(&c.s("TUTORIALTOTEM2"), &[&col(c, k)]),
            Tut::Lock => c.s("TUTORIALLOCK"),
            Tut::Steel => c.s("TUTORIALSTEEL"),
            _ => String::new(),
        };
        let cell = cell.or_else(|| (t == Tut::Gem).then(|| self.b.find(|t| t.att == Att::Gem).first().copied()).flatten());
        match t {
            Tut::Timer => f.show(2, true),
            Tut::Sandbox => f.show(3, true),
            Tut::Hint => {
                f.show(5, true);
                f.show(105, true);
                // у этого окна нет своей кнопки — закрывается щелчком
            }
            _ if cell.is_some() => {
                let at = center(cell.unwrap());
                let up = at.y < 400.; // окно под фишкой, стрелка вверх
                let wy = if up { at.y + 41. + 50. } else { at.y - 41. - 45. - 160. };
                let wx = (at.x - 256.).clamp(318., 1024. - 512. - 12.);
                f.show(1, true);
                f.show(101, true);
                f.show(if up { 200 } else { 201 }, true);
                f.text(101, text.trim_start_matches('\n'));
                let d = [wx - 394., wy - 80.];
                for g in [1, 101] {
                    f.group(g, |e| {
                        e.pos[0] += d[0];
                        e.pos[1] += d[1];
                    });
                }
                f.group(200, |e| (e.pos[0], e.pos[1]) = (at.x - 20., wy - 45.));
                f.group(201, |e| (e.pos[0], e.pos[1]) = (at.x - 20., wy + 141.));
            }
            _ => {
                f.show(0, true);
                f.show(100, true);
                f.text(100, text.trim_start_matches('\n'));
                if t == Tut::Base {
                    if let Some(m) = self.moves.first() {
                        self.hint = Some((*m, 1e9));
                    }
                }
            }
        }
        f.def.pos[2] = -90.;
        self.tut = Some((t, f));
        c.sfx("Hint");
    }

    // ------------------------------------------------------------- кадр

    pub fn update(&mut self, c: &mut Ctx, q: &mut Quest, set: &mut Settings) -> Option<Ev> {
        let dt = c.dt;
        self.t += dt;
        let click = self.form.update(c);
        if click == Some(11) || c.inp.esc {
            return Some(Ev::Menu);
        }
        if let Some((t, f)) = self.tut.as_mut() {
            let done = f.update(c) == Some(220) || c.inp.enter || c.inp.space || (*t == Tut::Hint && c.inp.pressed) || self.auto;
            self.vfx.update(dt);
            if done {
                self.tut = None;
                self.idle_t = 0.;
            }
            return None;
        }
        self.vfx.update(dt);
        for g in self.ghosts.iter_mut() {
            g.t += dt;
        }
        self.ghosts.retain(|g| g.t < POP_T);
        self.totem_t += dt;
        self.lamp.iter_mut().for_each(|l| *l += dt);
        if let Some(o) = self.totem_old.as_mut() {
            o.1 += dt;
            if o.1 > 0.15 {
                self.totem_old = None;
            }
        }
        self.gem_flash = (self.gem_flash - dt * 2.).max(0.);
        if let Some(t) = self.star_fly.as_mut() {
            *t += dt;
            if *t > 3.5 {
                self.star_fly = None;
            }
        }
        let mut boom = vec![];
        for f in self.fire.iter_mut() {
            f.t += dt;
            if f.t >= f.dur {
                boom.push(f.b);
            } else if f.t > 0. {
                let p = f.a.lerp(f.b, f.t / f.dur);
                self.vfx.puff(c, "firecloud", p, Vec2::ZERO, 0., rgba(255, 140, 40, 230), [44., 14.], 0.35, Blend::Add);
            }
        }
        self.fire.retain(|f| f.t < f.dur);
        for b in boom {
            c.sfx_at("TotemRed2", b.x);
            self.explosion(c, b, 60.);
            self.vfx.flash(c, "ring", b, rgba(255, 180, 80, 255), [30., 260.], 0.4);
        }
        let mut arrived = 0;
        for g in self.gems_fly.iter_mut() {
            g.t += dt;
            if g.t >= 1. {
                arrived += 1;
            }
        }
        self.gems_fly.retain(|g| g.t < 1.);
        if arrived > 0 {
            self.s.gems += arrived;
            self.gem_flash = 1.;
            c.sfx("GemIn");
        }

        let over = matches!(self.phase, Phase::Won(_) | Phase::Lost(_));
        if !over && !matches!(self.phase, Phase::Intro(_)) {
            let need = self.collected() < self.spec.gems_required;
            if need {
                self.s.elapsed += dt;
                self.s.time_left = (self.s.time_left - dt).max(0.);
                let sec = self.s.time_left.ceil() as i32;
                if sec != self.last_sec && sec <= 10 && sec > 0 {
                    c.sfx(if sec == 10 { "Warning" } else { "Tick" });
                }
                self.last_sec = sec;
            }
            if self.s.frenzy > 0. {
                self.s.frenzy -= dt;
                if c.rng.f() < dt * 14. {
                    let x = c.rng.range(335., 965.);
                    self.vfx.burst(c, "starparticle", vec2(x, 738.), rgba(255, 230, 90, 255), 1, 180., 16., 0.8);
                }
            } else {
                if self.s.sand >= 1. {
                    self.start_frenzy(c, q);
                }
                self.s.sand = (self.s.sand - sand_leak(self.level) * dt).clamp(0., 1.2);
            }
            self.s.adviser = (self.s.adviser - dt).max(0.);
        }

        if std::mem::take(&mut self.bonus_sound) {
            c.sfx("BonusDrop");
        }
        match &mut self.phase {
            Phase::Intro(t) => {
                *t += dt;
                let t = *t;
                let (done, landed) = self.b.settle(dt * 1.25);
                if landed > 0 {
                    c.sfx("Drop");
                }
                if done && t > 1.2 {
                    self.phase = Phase::Fall;
                }
            }
            Phase::Swap { a, b, t, back } => {
                *t += dt;
                let (a, b, tt, bk) = (*a, *b, *t, *back);
                if bk && tt >= SWAP_T && tt - dt < SWAP_T {
                    c.sfx("Wrong");
                    if set.tutorial && !set.seen[2] {
                        self.tuts.push_back((Tut::Wrong, None));
                    }
                }
                if tt >= SWAP_T * if bk { 2. } else { 1. } {
                    if bk {
                        self.phase = Phase::Idle;
                    } else {
                        self.b.swap(a, b);
                        self.settle(c, q);
                    }
                }
            }
            Phase::Burst { t, end, kills, bon } => {
                let start = *t < 0.;
                *t = if start { 0. } else { *t + dt };
                let (now, end) = (*t, *end);
                let mut ripe = vec![];
                let mut act = vec![];
                let (n, all) = (kills.len(), if start { bon.clone() } else { vec![] });
                kills.retain(|k| k.1 > now || { ripe.push(k.0); false });
                bon.retain(|b| b.3 > now || { act.push(*b); false });
                if start {
                    self.score_step(c, q, n, &all);
                }
                for b in act {
                    self.fire_bonus(c, b);
                }
                for p in ripe {
                    self.kill(c, p);
                }
                if now >= end {
                    self.refill();
                }
            }
            Phase::Act { t, end, ops, hits } => {
                *t += dt;
                let (now, end) = (*t, *end);
                let mut ripe = vec![];
                let mut rest = vec![];
                for (d, o) in std::mem::take(ops) {
                    if d <= now { ripe.push(o) } else { rest.push((d, o)) }
                }
                *ops = rest;
                let h = if now >= end { std::mem::take(hits) } else { vec![] };
                for o in ripe {
                    self.apply(c, o);
                }
                if now >= end {
                    if h.is_empty() { self.phase = Phase::Fall } else { self.start_burst(vec![], h, None) }
                }
            }
            Phase::Fall => {
                let (done, landed) = self.b.settle(dt);
                if landed > 0 {
                    c.sfx("Drop");
                }
                if done {
                    self.settle(c, q);
                }
            }
            Phase::Mix { t, done } => {
                *t += dt;
                let now = *t;
                if now > 0.4 && !*done {
                    *done = true;
                    let mut r = Rng(c.rng.next());
                    self.b.shuffle(&mut r);
                }
                if now > 0.8 {
                    self.phase = Phase::Fall;
                }
            }
            Phase::Idle => {
                let win = self.collected() >= self.spec.gems_required;
                if win {
                    if self.gems_fly.is_empty() && self.star_fly.is_none() {
                        self.phase = Phase::Won(0.);
                        c.sfx("EndLevel");
                        let m = c.s("LEVELCOMPLETE");
                        self.vfx.message(&m, vec2(649., 340.), YELLOW4, 1.4, 3.2);
                    }
                    return None;
                }
                if self.s.time_left <= 0. {
                    self.phase = Phase::Lost(0.);
                    c.sfx("Bad");
                    let m = c.s("TIMEUP");
                    self.vfx.message(&m, vec2(649., 230.), rgba(255, 60, 40, 255), 1.7, 3.4);
                    return None;
                }
                self.watch_tutorials(set);
                if !self.tuts.is_empty() {
                    self.open_tutorial(c, set);
                    return None;
                }
                self.idle_t += dt;
                if let Some(h) = self.hint.as_mut() {
                    h.1 -= dt;
                    if h.1 <= 0. {
                        self.hint = None;
                        self.idle_t = 0.;
                    }
                } else if self.idle_t > 5.5 && !self.moves.is_empty() {
                    let m = self.moves[c.rng.below(self.moves.len())];
                    self.hint = Some((m, 3.));
                }
                match click {
                    Some(10) if !self.moves.is_empty() => {
                        self.hint = Some((self.moves[c.rng.below(self.moves.len())], 4.));
                        self.s.hint_used = true;
                        self.s.time_left = (self.s.time_left - 5.).max(0.);
                        c.sfx("Hint");
                        let m = c.s("PENALTY");
                        self.vfx.message(&m, vec2(150., 180.), rgba(255, 90, 60, 255), 0.55, 1.5);
                    }
                    Some(12) | Some(13) if self.s.shuffles > 0 => {
                        self.s.shuffles -= 1;
                        let m = c.s("SHUFFLING");
                        self.vfx.message(&m, vec2(649., 384.), WHITE4, 1.4, 1.);
                        return {
                            self.mix(c);
                            None
                        };
                    }
                    _ => {}
                }
                if self.auto {
                    self.auto_t += dt;
                    if self.auto_t > self.pace && !self.moves.is_empty() {
                        self.auto_t = 0.;
                        // неспешный игрок видит не лучший ход, а какой-нибудь
                        let (a, b) = if self.pace > 1. && c.rng.f() < 0.5 {
                            self.moves[c.rng.below(self.moves.len())]
                        } else {
                            self.best_move()
                        };
                        self.try_swap(c, a, b);
                    }
                } else {
                    self.input(c);
                }
            }
            Phase::Won(t) => {
                *t += dt;
                let now = *t;
                // поле рассыпается искрами снизу вверх
                let row = 7 - ((now * 5.) as i32).clamp(0, 7) as usize;
                for x in 0..8 {
                    if now > 0.4 && self.b.at((x, row)).is_some() && c.rng.f() < 0.35 {
                        self.b.at_mut((x, row)).unwrap().att = Att::None;
                        self.kill(c, (x, row));
                    }
                }
                if now > 2.6 {
                    return Some(Ev::Won);
                }
            }
            Phase::Lost(t) => {
                let prev = *t;
                *t += dt;
                let now = *t;
                if prev < 0.8 && now >= 0.8 {
                    c.sfx("LifeLostBack");
                    let m = c.s("LIFELOST");
                    self.vfx.message(&m, vec2(649., 460.), WHITE4, 1.1, 2.4);
                }
                if prev < 1.8 && now >= 1.8 {
                    c.sfx("LifeLost");
                    self.vfx.burst(c, "spark", vec2(649., 340.), rgba(255, 60, 40, 255), 50, 420., 16., 1.);
                }
                if now > 3.4 {
                    return Some(Ev::Lost);
                }
            }
        }
        None
    }

    /// Простой игрок для сквозной проверки: предпочитает кристаллы, бонусы и длинные ряды.
    fn best_move(&self) -> (P, P) {
        let score = |m: &(P, P)| {
            let mut b = self.b.clone();
            b.swap(m.0, m.1);
            let mut s = 0;
            for g in b.matches() {
                s += g.cells.len() * 2 + (Some(g.color) == self.s.totem) as usize * 4;
                for p in &g.cells {
                    s += match b.at(*p).unwrap().att {
                        Att::Gem => 6,
                        Att::Bonus(..) => 5,
                        Att::None => 0,
                    };
                }
            }
            s
        };
        *self.moves.iter().max_by_key(|m| score(m)).unwrap()
    }

    // ------------------------------------------------------------- отрисовка

    pub fn draw(&mut self, c: &mut Ctx) {
        draw_field(c, true);
        self.draw_tokens(c);
        self.draw_bars(c);
        self.draw_hud(c);
        self.draw_totems(c);
        self.vfx.draw(c);
        for f in self.fire.iter().filter(|f| f.t > 0.) {
            let p = f.a.lerp(f.b, f.t / f.dur);
            c.glow("halo1", p, 90., self.t * 9., -52., rgba(255, 150, 50, 255));
        }
        for g in &self.gems_fly {
            let to = vec2(447. + 400. * (self.s.gems as f32 / self.spec.gems_required as f32).min(1.), 26.);
            let k = smooth(g.t);
            let mid = (g.from + to) * 0.5 + vec2(-60., 60.);
            let p = g.from.lerp(mid, k).lerp(mid.lerp(to, k), k);
            c.glow("halo1", p, 90., self.t * 2., -53., fade(gem_color(g.kind), 0.7));
            draw_gem(c, g.kind, p, 48. * (1. - 0.25 * k), -54.);
        }
        if let Some(t) = self.star_fly {
            let k = smooth((t - 0.5) / 1.);
            let out = smooth((t - 3.) / 0.5);
            let p = vec2(649., 730.).lerp(vec2(649., 288.), k).lerp(vec2(138., 500.), out);
            let sz = 40. + 120. * k - 110. * out;
            c.glow("halo1", p, sz * 2.4, self.t, -61., rgba(255, 255, 128, 200));
            c.spr("bigstar", [0., 0., 202., 192.], p, vec2(sz, sz * 0.95), (1. - k) * 6. + (self.t * 2.).sin() * 0.1, -62., Blend::Alpha, WHITE4);
            if t > 1.4 && t < 3. {
                let m = c.s("BONUSSTAR");
                c.text_c(&m, vec2(649., 400.), -62., ts(2, 1., rgba(255, 255, 80, 255), Align::Center));
            }
        }
        if let Phase::Lost(t) = self.phase {
            if t > 0.4 && t < 1.8 {
                let k = smooth((t - 0.4) / 0.6);
                let p = vec2(130., 430.).lerp(vec2(649., 340.), k);
                let s = 52. + 52. * k;
                c.glow("halo1", p, s * 2., self.t, -58., rgba(255, 80, 40, 220));
                c.spr("bonus3", [102., 94., 154., 146.], p, vec2(s, s), 0., -59., Blend::Alpha, WHITE4);
            }
        }
        if let Some((t, f)) = &self.tut {
            let t = *t;
            f.draw(c);
            if t == Tut::Base {
                if let Some(((a, b), _)) = self.hint {
                    self.draw_pair(c, a, b, 1.);
                    let mid = (center(a) + center(b)) * 0.5;
                    let bob = (self.t * 12.).sin() * 6.;
                    let from = vec2(mid.x + 40., mid.y - 90. + bob);
                    c.img("butstartoptions", [0., 190., 40., 254.], [from.x - 60., from.y, 40., 64.], -91., Blend::Alpha, WHITE4);
                }
            }
        }
    }

    fn draw_tokens(&self, c: &mut Ctx) {
        let hover = Self::cell_at(c.inp.m).filter(|_| self.tut.is_none() && self.idle());
        let clip = |y: f32| y > ORG.y - 40.;
        for p in Board::cells() {
            let Some(t) = self.b.at(p) else { continue };
            let mut at = center(p) + vec2(0., t.y);
            let mut scale = 1.;
            let mut ang = 0.;
            match &self.phase {
                Phase::Swap { a, b, t, back } if *a == p || *b == p => {
                    let k = t / SWAP_T;
                    let k = smooth(if *back && k > 1. { 2. - k } else { k });
                    let o = if *a == p { *b } else { *a };
                    at = at.lerp(center(o), k);
                    scale = 1. + (k * PI).sin() * if *a == p { 0.08 } else { -0.06 };
                }
                Phase::Mix { t, .. } if t < &0.8 => {
                    let mid = ORG + vec2(332., 332.);
                    let k = (t / 0.8 * PI).sin();
                    let d = Vec2::from_angle(k * 2.2).rotate(center(p) - mid);
                    at = mid + d * (1. - 0.85 * k);
                    scale = 1. - 0.3 * k;
                    ang = k * 3.;
                }
                _ => {}
            }
            if !clip(at.y) {
                continue;
            }
            let sel = self.sel == Some(p);
            if sel {
                scale *= 1. + 0.03 * (self.t * 9.).sin();
            }
            draw_token(c, t, at, scale, ang, 1., self.t, -1.);
            if (hover == Some(p) || sel) && t.free() {
                let a = if sel { 0.5 + 0.2 * (self.t * 7.).sin() } else { 0.25 };
                c.spr("caps_l", cap_src(t.kind), at, vec2(78., 78.) * scale, ang, -1.9, Blend::Add, fade(CAP_COLORS[t.kind as usize], a));
            }
            if sel {
                c.spr("selector", [0., 0., 64., 64.], at, vec2(84., 84.), 0., -3., Blend::Alpha, WHITE4);
            }
        }
        for g in &self.ghosts {
            let k = g.t / POP_T;
            draw_token(c, &g.tok, g.at, 1. - 0.7 * k, k * 0.6, 1. - k, self.t, -1.5);
            c.spr("caps_l", cap_src(g.tok.kind), g.at, vec2(78., 78.) * (1. + 0.3 * k), 0., -1.9, Blend::Add, [1., 1., 1., 0.8 * (1. - k)]);
        }
        if let Some(((a, b), left)) = self.hint {
            if self.tut.is_none() && self.idle() {
                self.draw_pair(c, a, b, left.min(1.));
            }
        }
        if self.s.adviser > 0. && self.idle() {
            for &(a, b) in &self.moves {
                let vert = a.0 == b.0;
                let o = (self.t * 5.).sin() * 4.;
                let at = (center(a) + center(b)) * 0.5 + if vert { vec2(0., o) } else { vec2(o, 0.) };
                let r = if vert { PI / 2. } else { 0. };
                c.glow("spark", at, 60., 0., -9., rgba(255, 255, 80, 150));
                c.spr("bonus4", [12., 183., 52., 209.], at, vec2(40., 26.), r, -10., Blend::Alpha, WHITE4);
            }
        }
    }
    fn draw_pair(&self, c: &mut Ctx, a: P, b: P, k: f32) {
        let pulse = 0.5 + 0.5 * (self.t * 6.).sin();
        for p in [a, b] {
            let Some(t) = self.b.at(p) else { continue };
            c.glow("halo1", center(p), 120., self.t, -2.4, fade(rgba(255, 255, 160, 255), k * 0.55 * pulse));
            c.spr("caps_l", cap_src(t.kind), center(p), vec2(78., 78.), 0., -2.5, Blend::Add, [1., 1., 1., k * 0.9 * pulse]);
            c.spr("selector", [0., 0., 64., 64.], center(p), Vec2::splat(82. + 5. * pulse), 0., -3., Blend::Alpha, [1., 1., 1., k]);
        }
    }

    fn draw_bars(&self, c: &mut Ctx) {
        // шкала кристаллов
        let f = (self.s.gems as f32 / self.spec.gems_required.max(1) as f32).min(1.);
        gem_bar(c, f, self.gem_flash, self.t);
        let left = self.spec.gems_required.saturating_sub(self.s.gems);
        let txt = format!("{}/{}", self.s.gems.min(self.spec.gems_required), self.spec.gems_required);
        let _ = left;
        c.text(&txt, ORG.x + 536., ORG.y - 28., 116., -8., ts(1, 1., [1., 1., 1., 1.], Align::Center));
        // песочница
        let (fr, total) = (self.s.frenzy, 10. + 5. * self.sand_lvl as f32);
        let lvl = if fr > 0. { fr / total } else { self.s.sand.min(1.) };
        sandbox(c, lvl, fr > 0., self.t);
        if fr > 0. {
            let n = (self.s.dust * 19.).ceil() as i32;
            for i in 0..19 {
                let on = i < n;
                let col = if on { rgba(255, 255, 128, 255) } else { rgba(1, 221, 255, 70) };
                let x = 331.5 + 14. + i as f32 * 32.;
                let s = if on { 30. + 3. * (self.t * 8. + i as f32).sin() } else { 24. };
                c.spr("scorefrenzystar", [0., 0., 32., 32.], vec2(x + 18., 742.), vec2(s, s), 0., -7., Blend::Add, col);
            }
        }
    }

    fn draw_hud(&mut self, c: &mut Ctx) {
        let hov = self.form.hover();
        self.form.group(2, |e| e.checked = hov == Some(10));
        let tut = self.tut.is_some();
        self.form.show(15, hov == Some(10) && !tut);
        self.form.show(105, hov == Some(10) && !tut);
        let sh = matches!(hov, Some(12) | Some(13)) && !tut;
        for g in [201, 203] {
            self.form.show(g, sh);
        }
        self.form.show(202, false);
        if sh {
            if let Some(e) = self.form.nth(202, (hov == Some(13)) as usize) {
                e.hidden = false;
            }
        }
        let n = self.s.shuffles;
        self.form.id(12, |e| e.hidden = n < 1);
        self.form.id(13, |e| e.hidden = n < 2);
        let total = self.base_score + self.s.score;
        self.form.text(6, &spaced(total));
        let low = self.s.time_left < 20. && self.collected() < self.spec.gems_required;
        let glow = 0.5 + 0.5 * (self.t * 8.).sin();
        if let Some(e) = self.form.nth(8, 1) {
            e.hidden = !low;
            e.color = Some([1., 0.12, 0.12, glow]);
        }
        self.form.draw(c);
        clock(c, self.s.time_left, self.total, self.t);
        let lives = self.lives + ((total / 200_000) - (self.base_score / 200_000)) as i32;
        lives_label(c, lives);
        if self.s.adviser > 0. {
            c.glow("halo1", vec2(160., 354.), 190., self.t * 0.7, -33., rgba(200, 200, 255, 170));
            let s = (self.s.adviser.ceil() as i32).to_string();
            c.text_c(&s, vec2(162., 354.), -36., ts(2, 1.3, rgba(255, 255, 140, 255), Align::Center));
        }
    }

    fn draw_totems(&self, c: &mut Ctx) {
        draw_totem_stand(c, &self.totem_lvl, self.s.totem);
        let show = |c: &mut Ctx, k: u8, scale: f32, a: f32| {
            let lvl = self.totem_lvl[k as usize].max(1);
            let base = vec2(138., 588.) - vec2(128., 128.) * scale;
            totem_sprites(c, k, "Shadow", lvl, "totemshadows", base, scale, -49., fade(WHITE4, a * 0.9));
            let tex = format!("{}totem", TOTEMS[k as usize]);
            totem_sprites(c, k, "Main", lvl, &tex, base, scale, -50., fade(WHITE4, a));
        };
        if let Some((k, t)) = self.totem_old {
            let x = 1. - t / 0.15;
            show(c, k, 0.4 + 0.6 * x, x);
        }
        if let Some(k) = self.s.totem {
            let x = smooth(self.totem_t / 0.2);
            show(c, k, 0.35 + 0.65 * x, x);
            if self.totem_t > 0.15 {
                let sec = TOTEMS[k as usize];
                let col = c.totem.color(sec, "ShineColor").unwrap_or(WHITE4);
                for i in 0..self.s.streak.min(3) as usize {
                    let (Some(d), Some(src)) =
                        (c.totem.arr::<5>(sec, &format!("LightSprite{i}")), c.totem.arr::<4>(sec, &format!("LightSpriteT{i}")))
                    else {
                        continue;
                    };
                    let a = smooth(self.lamp[i] / 0.25);
                    let dst = [10. + d[0], 460. + d[1], d[3], d[4]];
                    c.img("totemlights", src, dst, -51., Blend::Alpha, [1., 1., 1., a]);
                    let at = vec2(dst[0] + d[3] * 0.5, dst[1] + d[4] * 0.5);
                    let burst = (1. - self.lamp[i]).max(0.);
                    let p = 0.25 + 0.1 * (self.t * 4. + i as f32).sin() + burst * 0.7;
                    c.glow("halo1", at, d[3] * (2.2 + burst * 3.), self.t * 0.6, -51.5, fade(col, p * a));
                }
            }
        }
    }
}

// ------------------------------------------------------------------- общие детали

pub fn cap_src(k: u8) -> [f32; 4] {
    let (x, y) = ((k % 3) as f32 * 80., (k / 3) as f32 * 80.);
    [x, y, x + 78., y + 78.]
}
pub fn draw_gem(c: &mut Ctx, k: u8, at: Vec2, size: f32, z: f32) {
    let (x, y) = ((k % 4) as f32 * 48., (k / 4) as f32 * 48.);
    c.spr("allgems", [x, y, x + 48., y + 48.], at, vec2(size, size), 0., z, Blend::Alpha, WHITE4);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_token(c: &mut Ctx, t: &Tok, at: Vec2, scale: f32, ang: f32, a: f32, time: f32, z: f32) {
    let col = [1., 1., 1., a];
    let tex = if t.att == Att::Gem { "caps_d" } else { "caps" };
    c.spr(tex, cap_src(t.kind), at, vec2(78., 78.) * scale, ang, z, Blend::Alpha, col);
    match t.att {
        Att::Gem => {
            let p = (time * 1.7 + at.x * 0.03 + at.y * 0.05).sin();
            c.glow("spark", at, 58. * scale, 0., z - 0.2, fade(gem_color(t.kind), (0.32 + 0.2 * p) * a));
            // редкий блик на гранях
            let k = (time * 0.6 + at.x * 0.017 + at.y * 0.031).fract();
            if k < 0.12 {
                let s = (k / 0.12 * PI).sin();
                c.spr("gemflares", [0., 0., 64., 64.], at + vec2(-7., -9.), Vec2::splat(46. * s), k * 6., z - 0.3, Blend::Add, [1., 1., 1., a]);
            }
        }
        Att::Bonus(k, l) => draw_bonus(c, k, l, at, scale, a, time, z - 0.3),
        Att::None => {}
    }
    if t.lock > 0 {
        let src = if t.lock > 1 { [97., 2., 179., 86.] } else { [4., 2., 86., 86.] };
        c.spr("chain", src, at, vec2(82., 84.) * scale, ang, z - 0.6, Blend::Alpha, col);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_bonus(c: &mut Ctx, k: u8, lvl: u8, at: Vec2, s: f32, a: f32, t: f32, z: f32) {
    let w = [1., 1., 1., a];
    let l = lvl.min(3) as usize;
    let (gx, gy) = ((l % 2) as f32, (l / 2) as f32);
    match k {
        TNT => {
            let src = [gx * 86., gy * 92., gx * 86. + 85., gy * 92. + 90.];
            c.spr("bonus1", src, at, vec2(85., 90.) * s, 0., z, Blend::Alpha, w);
            let f = 0.8 + 0.3 * (t * 23.).sin();
            c.glow("spellfuzzy", at + vec2(26., -30.) * s, 30. * f * s, t * 7., z - 0.1, [1., 0.85, 0.4, a]);
        }
        FLASH => {
            let src = [gx * 88., gy * 92., gx * 88. + 87., gy * 92. + 90.];
            c.spr("bonus2", src, at, vec2(87., 90.) * s, 0., z, Blend::Alpha, w);
            c.spr("bonus2", [181., 5., 253., 77.], at, vec2(50., 50.) * s, 0., z - 0.05, Blend::Alpha, w);
            let p = 0.8 + 0.2 * (t * 8.).sin();
            c.glow("spellfuzzy", at, 44. * p * s, t * 5., z - 0.1, [0.75, 0.85, 1., a]);
        }
        TIME => {
            c.spr("bonus3", [0., 0., 88., 88.], at, vec2(72., 72.) * s, 0., z, Blend::Alpha, w);
            for (src, len, sp) in [([205., 228., 255., 244.], 34., 1.5), ([163., 228., 203., 244.], 25., 0.125)] {
                let r = t * sp;
                let d = Vec2::from_angle(r) * len * 0.36 * s;
                c.spr("bonus3", src, at + d, vec2(len, 11.) * s, r, z - 0.1, Blend::Alpha, w);
            }
            let txt = format!("+{}", 10 + 5 * lvl);
            c.text_c(&txt, at + vec2(0., 24.) * s, z - 0.2, ts(0, 0.8 * s, [0.5, 1., 0.3, a], Align::Center));
        }
        ADVISER => {
            c.spr("bonus4", [178., 2., 252., 76.], at + vec2(1., -1.), vec2(70., 70.) * s, 0., z, Blend::Alpha, w);
            let src = [[0., 0., 86., 87.], [88., 0., 174., 87.], [0., 88., 86., 175.], [0., 88., 86., 175.]][l];
            c.spr("bonus4", src, at, vec2(86., 87.) * s, 0., z - 0.05, Blend::Alpha, w);
            let o = (t * 5.).sin() * 4.;
            c.spr("bonus4", [12., 183., 52., 209.], at + vec2(o, 0.), vec2(40., 26.) * s, 0., z - 0.1, Blend::Alpha, w);
            if l == 3 {
                c.glow("halo1", at, 90. * s, t, z - 0.15, [1., 0.9, 0.3, 0.35 * a]);
            }
        }
        SCORE => {
            for i in 0..8 {
                let r = t * 1.6 + i as f32 / 8. * TAU;
                let d = Vec2::from_angle(r) * 33. * s;
                let row = ((t * 20. + i as f32) as i32 % 8) as f32;
                let y = 96. + if row < 4. { row } else { 7. - row } * 24.;
                c.spr("bonus3", [56., y, 78., y + 24.], at + d, vec2(18., 19.) * s, 0., z, Blend::Alpha, w);
            }
            let src = [[10., 95., 46., 129.], [10., 131., 48., 165.], [10., 167., 48., 201.], [5., 203., 52., 237.]][l];
            let sz = vec2(src[2] - src[0], src[3] - src[1]) * (1.05 + 0.05 * (t * 5.).sin()) * s;
            c.glow("spark", at, 62. * s, 0., z - 0.05, [0.2, 0.7, 0.2, 0.7 * a]);
            c.spr("bonus3", src, at, sz, 0., z - 0.1, Blend::Alpha, w);
        }
        _ => {
            let k = 0.92 + 0.08 * (t * 3.).sin();
            c.spr("bonus5", [0., 64., 64., 128.], at, Vec2::splat(74. * k * s), t * 1.5, z, Blend::Add, w);
            c.spr("bonus5", [64., 64., 128., 128.], at, Vec2::splat(58. * s), -t * 0.8, z - 0.1, Blend::Add, w);
            let n = l + 1;
            for i in 0..n {
                let r = t * 2. + i as f32 / n as f32 * TAU;
                c.glow("spark", at + Vec2::from_angle(r) * 34. * s, 22. * s, 0., z - 0.2, w);
            }
        }
    }
}

/// Рамка поля и сетка из `Skin.cfg [FrameQuest]`.
pub fn draw_field(c: &mut Ctx, grid: bool) {
    for i in 0..14 {
        if !grid && (1..10).contains(&i) {
            continue;
        }
        let g = |k: &str| c.skin.vec("FrameQuest", &format!("{k}{i}"));
        let (d, uv) = (g("Element"), g("TCoords"));
        if d.len() < 4 || uv.len() < 8 {
            continue;
        }
        let blend = c.skin.get("FrameQuest", &format!("Method{i}")).map_or(Blend::Alpha, blend_of);
        let tex = c.tid(if i < 10 { "frameback" } else { "frame" });
        let (w, h) = (c.tex[tex].w, c.tex[tex].h);
        let u = [0, 1, 2, 3].map(|j| vec2(uv[j * 2] * w, uv[j * 2 + 1] * h));
        // рамка поверх фишек, сетка под ними
        let z = if i < 10 { 5. - i as f32 * 0.01 } else { -5. };
        c.quad(tex, rect_pts([ORG.x + d[0], ORG.y + d[1], d[2], d[3]]), u, z, blend, WHITE4);
    }
}

pub fn gem_bar(c: &mut Ctx, f: f32, flash: f32, t: f32) {
    let (x, y, w) = (447., 9.5, 402.);
    let o = (t * 12.) % 256.;
    let mut a = 0.;
    while a < w * f {
        let seg = (w * f - a).min(128.);
        let u = (a + o) % 128.;
        c.img("gemprogress", [u, 97., u + seg, 127.], [x + a, y, seg, 32.], -5.5, Blend::Alpha, WHITE4);
        a += seg;
    }
    c.img("gemprogress", [0., 2., 256., 44.], [x - 1.5, y - 6., 256., 42.], -5.7, Blend::Alpha, WHITE4);
    c.img("gemprogress", [0., 50., 150., 92.], [x + 254.5, y - 6., 150., 42.], -5.7, Blend::Alpha, WHITE4);
    if flash > 0. {
        c.glow("halo1", vec2(x + w * f, y + 16.), 160. * flash, t * 3., -6., rgba(255, 255, 200, (230. * flash) as u8));
    }
}

pub fn sandbox(c: &mut Ctx, lvl: f32, frenzy: bool, t: f32) {
    let (x0, y0) = (331.5, 725.5);
    let tex = c.tid("sandbox");
    let col = if frenzy { rgba(255, 240, 130, 255) } else { WHITE4 };
    let h = |i: usize| {
        let w = (i as f32 * 1.7).sin() * 1.3 + (i as f32 * 0.6 + t * 0.3).sin() * 1.1;
        (lvl * 32. + if lvl > 0.02 { w } else { 0. }).clamp(0., 32.)
    };
    if lvl > 0.005 {
        for i in 0..40 {
            let (a, b) = (h(i), h(i + 1));
            let (xa, xb) = (x0 + i as f32 * 16., x0 + (i + 1) as f32 * 16.);
            let p = [vec2(xa, y0 + 32. - a), vec2(xb, y0 + 32. - b), vec2(xb, y0 + 32.), vec2(xa, y0 + 32.)];
            let (ua, ub) = (i as f32 * 16., (i + 1) as f32 * 16.);
            c.quad(tex, p, [vec2(ua, 32. - a), vec2(ub, 32. - b), vec2(ub, 32.), vec2(ua, 32.)], -5.2, Blend::Alpha, col);
        }
    }
    let g = rgba(108, 200, 247, 255);
    for (src, dx) in [([16., 3., 256., 38.], 0.), ([0., 45., 256., 80.], 240.), ([94., 87., 238., 122.], 496.)] {
        let w = src[2] - src[0];
        c.img("sandboxglass", src, [x0 + dx, y0 - 1., w, 35.], -5.4, Blend::Alpha, g);
    }
    for (src, dx) in [([0., 0., 256., 42.], 0.), ([10., 42., 256., 84.], 256.), ([96., 84., 254., 126.], 502.)] {
        let w = src[2] - src[0];
        c.img("sandboxfront", src, [x0 - 10. + dx, y0 - 5., w, 42.], -5.6, Blend::Alpha, WHITE4);
    }
}

/// Часы: заливка оставшихся минут и стрелка (циферблат идёт против часовой).
pub fn clock(c: &mut Ctx, left: f32, total: f32, t: f32) {
    let tilt = c.skin.f("PanelQuest", "GlobalAngle", 0.);
    let f = left / total.max(1.);
    let col = if f > 0.4 {
        [0., 1., 0., 0.4]
    } else if f > 0.2 {
        [1., 1., 0., 0.4]
    } else {
        [1., 0., 0., 0.4]
    };
    let full = (left / 720.).min(1.) * TAU;
    let dir = |a: f32| Vec2::from_angle(-PI / 2. - a + tilt);
    let tex = c.tid("clockfilling");
    let n = (full / 0.15).ceil() as i32;
    for i in 0..n {
        let (a, b) = (full * i as f32 / n as f32, full * (i + 1) as f32 / n as f32);
        let (p, q) = (dir(a), dir(b));
        let (ua, ub) = (vec2(64., 64.) + p * 55., vec2(64., 64.) + q * 55.);
        c.quad(tex, [CLOCK, CLOCK + p * 55., CLOCK + q * 55., CLOCK], [vec2(64., 64.), ua, ub, vec2(64., 64.)], -32., Blend::Alpha, col);
    }
    let a = -full + tilt + if left < 10. { (t * 30.).sin() * 0.02 } else { 0. };
    let arm = |o: Vec2| CLOCK + o + Vec2::from_angle(a).rotate(vec2(0., -25.));
    c.spr("panelglass", [164., 0., 188., 76.], arm(vec2(-2., 2.)), vec2(24., 76.), a, -34., Blend::Mul, WHITE4);
    c.spr("panelglass", [188., 0., 212., 76.], arm(Vec2::ZERO), vec2(24., 76.), a, -35., Blend::Alpha, WHITE4);
    let s = if left < 60. { format!("{}", left.ceil() as i32) } else { mmss(left.ceil()) };
    let warn = left < 20.;
    let tc = if warn { rgba(255, 90, 70, 255) } else { rgba(255, 255, 72, 255) };
    c.text(&s, 176., 22., 90., -35., ts(2, 0.75, tc, Align::Center));
}
pub fn lives_label(c: &mut Ctx, n: i32) {
    c.text("Жизни:", 34., 318., 90., -35., ts(0, 0.9, YELLOW4, Align::Left));
    c.text(&n.to_string(), 34., 340., 70., -35., ts(2, 1., WHITE4, Align::Center));
}

#[allow(clippy::too_many_arguments)]
pub fn totem_sprites(c: &mut Ctx, k: u8, kind: &str, lvl: u8, tex: &str, base: Vec2, scale: f32, z: f32, col: Rgba) {
    let sec = TOTEMS[k as usize];
    let n = c.totem.f(sec, &format!("{kind}{lvl}SpritesCount"), 0.) as i32;
    for i in 0..n {
        let d = c.totem.vec(sec, &format!("{kind}{lvl}Sprite{i}"));
        let Some(src) = c.totem.arr::<4>(sec, &format!("{kind}{lvl}SpriteT{i}")) else { continue };
        if d.len() < 5 {
            continue;
        }
        let zo = c.totem.f(sec, &format!("{kind}{lvl}SpriteZOrder{i}"), 0.);
        let dst = [base.x + d[0] * scale, base.y + d[1] * scale, d[3] * scale, d[4] * scale];
        let blend = if kind == "Shadow" { Blend::Mul } else { Blend::Alpha };
        c.img(tex, src, dst, z + zo * 0.1 - i as f32 * 0.01, blend, col);
    }
}

/// Постамент: силуэты некупленных и статуэтки купленных тотемов.
pub fn draw_totem_stand(c: &mut Ctx, lv: &[u8; 7], active: Option<u8>) {
    c.img("totembase", [0., 0., 192., 192.], [48., 474., 192., 192.], -37., Blend::Alpha, WHITE4);
    for k in 0..7u8 {
        let g = |s: &str| c.totem.vec("Shared", &format!("{s}{k}"));
        if lv[k as usize] == 0 {
            let (d, uv) = (g("Dark"), g("DarkT"));
            let tex = c.tid(if g("DarkTexture").first() == Some(&1.) { "totemdark2" } else { "totembase" });
            if d.len() >= 5 && uv.len() >= 8 {
                let u = [0, 1, 2, 3].map(|j| vec2(uv[j * 2], uv[j * 2 + 1]));
                c.quad(tex, rect_pts([d[0], d[1], d[3], d[4]]), u, -38., Blend::Mul, WHITE4);
            }
        } else if active != Some(k) {
            let p = g("SmallPos");
            totem_sprites(c, k, "Small", lv[k as usize], "smalltotem1", vec2(p[0], p[1]), 1., -40., WHITE4);
        }
    }
}
