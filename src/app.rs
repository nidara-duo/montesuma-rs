//! Экраны, модальные окна и ход кампании.

use crate::bg::Bg;
use crate::ctx::*;
use crate::form::{Form, draw_frame};
use crate::game::{Ev, Game};
use crate::mini::{MiniEv, MiniGame};
use crate::parse::*;
use crate::save::*;
use crate::shop::{Shop, ShopEv, shop_backdrop};
use macroquad::prelude::*;
use std::collections::VecDeque;

/// Итоги последнего уровня для экрана статистики.
#[derive(Clone, Default)]
struct Summary {
    level: u32,
    score: i64,
    time: f32,
    row: [u32; 4],
    best: ((i64, String), (f32, String)),
    mini: Option<bool>,
}

enum Scr {
    Menu(Form),
    Intro(Form, usize),
    Map(Form, f32, Vec2, Vec2),
    News(Form, bool),
    Shop(Shop),
    Level(Box<Game>),
    Light(Form),
    Stats(Form),
    Mini(Box<MiniGame>),
    Win(Form),
}

#[derive(Clone, PartialEq)]
enum Act {
    None,
    Delete(String),
    NewGame,
    Hard,
    LeaveShop,
}

enum Kind {
    Options,
    Profiles { scroll: usize, sel: usize },
    NewProfile { name: String, err: bool },
    Help,
    High,
    Trophies,
    Pause,
    Msg(Act),
    StartQuest,
}
struct Modal {
    k: Kind,
    f: Form,
}

pub struct App {
    pub store: Store,
    q: Option<Quest>,
    scr: Scr,
    modals: Vec<Modal>,
    bg: Bg,
    sum: Summary,
    popups: VecDeque<usize>,
    popup_t: f32,
    fade: f32,
    t: f32,
    pub quit: bool,
    pub auto: bool,
    save_t: f32,
    winbox: Form,
    pub finished: bool,
}

fn scene(level: u32) -> (&'static str, usize) {
    let (e, n) = episode_of(level);
    (EPISODES[e as usize - 1].0, n as usize - 1)
}

impl App {
    pub fn new(c: &mut Ctx, store: Store) -> App {
        let mut winbox = Form::new(c, "WinBox");
        winbox.text(-1, "");
        let mut a = App {
            store,
            q: None,
            scr: Scr::Menu(Form::new(c, "MainMenu")),
            modals: vec![],
            bg: Bg::default(),
            sum: Summary::default(),
            popups: VecDeque::new(),
            popup_t: 0.,
            fade: 1.,
            t: 0.,
            quit: false,
            auto: false,
            save_t: 0.,
            winbox,
            finished: false,
        };
        a.apply_options(c);
        a.menu(c);
        a
    }

    pub fn apply_options(&self, c: &mut Ctx) {
        let o = &self.store.opt;
        c.audio.sound_volume = o.sound;
        c.audio.music_volume = o.music;
        c.gamma = o.gamma;
        c.hq = o.hq;
        c.wide = o.wide;
    }

    // --------------------------------------------------------- переходы

    fn go(&mut self, s: Scr) {
        self.scr = s;
        self.fade = 1.;
    }
    fn menu(&mut self, c: &mut Ctx) {
        self.q = None;
        self.bg.set("MainMenu", 0);
        c.audio.music(1);
        let mut f = Form::new(c, "MainMenu");
        let name = self.store.opt.profile.clone();
        f.text(1, &if name.is_empty() { c.s("WELCOME").trim_end_matches([',', ' ']).to_string() } else { format!("{}{name}!", c.s("WELCOME")) });
        self.go(Scr::Menu(f));
        if self.store.profiles().is_empty() && !self.auto {
            self.new_profile(c, true);
        }
    }
    fn save(&mut self) {
        if let Some(q) = self.q.as_mut() {
            if let Scr::Level(g) = &self.scr {
                q.active = g.snapshot();
            }
            self.store.save_quest(q);
        }
        self.store.save_profile();
    }
    pub fn save_all(&mut self) {
        // снимок уровня, законченного в эту секунду, не нужен: он будет сыгран заново
        self.save();
        self.store.save_options();
    }

    fn start_new(&mut self, c: &mut Ctx, hard: bool) {
        let q = Quest { hard, ..Default::default() };
        self.store.save_quest(&q);
        self.store.save_episode(&q);
        self.q = Some(q);
        let mut f = Form::new(c, "Intro");
        if let Some(e) = f.nth(1, 1) {
            e.hidden = true;
        }
        self.bg.set("Museum", 0);
        c.audio.music(2);
        self.go(Scr::Intro(f, 0));
    }
    fn resume(&mut self, c: &mut Ctx) {
        let Some(q) = self.store.load_quest() else { return self.start_new(c, false) };
        let (stage, active) = (q.stage, q.active.is_some());
        self.q = Some(q);
        match stage {
            _ if active => self.level(c),
            Stage::Bonus => self.mini(c),
            Stage::Shop | Stage::Level => self.shop(c),
            Stage::Map => self.map(c, false),
        }
    }

    pub fn map(&mut self, c: &mut Ctx, fly: bool) {
        c.audio.music(1);
        let Some(q) = self.q.as_mut() else { return };
        q.stage = Stage::Map;
        let (ep, _) = episode_of(q.level);
        if q.level == episode_start(ep) && q.active.is_none() {
            self.store.save_episode(q);
        }
        self.store.save_quest(q);
        let mut f = Form::new(c, "Map");
        for e in 2..=5 {
            f.show(e, ep >= e as u32);
        }
        for i in 1..=4 {
            f.show(10 + i, ep > i as u32);
            f.show(20 + i, ep > i as u32);
        }
        let mut tick = |lvl: u32| {
            let (e, n) = episode_of(lvl);
            let g = (e * 100 + n) as i32;
            let r = f.nth(g, 0).map_or([0.; 3], |e| e.pos);
            vec2(r[0], r[1])
        };
        let (a, b) = (tick(q.level.max(2) - 1), tick(q.level));
        for l in 1..=LAST_LEVEL {
            let (e, n) = episode_of(l);
            f.show((e * 100 + n) as i32, l < q.level);
        }
        f.show(30, false);
        f.show(31, false);
        let (e, n) = episode_of(q.level);
        f.text(10, &format!("{e}-{n}"));
        let story = if q.level >= 2 { c.story.get(q.level as usize - 2).cloned().unwrap_or_default() } else { String::new() };
        // запись дневника — по центру панели; длинные записи чуть плотнее
        let mut k = 1.3;
        let hh = |k: f32| c.text_h(&story, 354., TextStyle { interval: k, ..ts(0, 1., WHITE4, Align::Center) });
        while hh(k) > 412. && k > 0.8 {
            k -= 0.05;
        }
        let y = ((424. - hh(k)) * 0.5).max(0.);
        f.text(1, &story);
        f.group(1, |e| (e.note, e.interval) = ([0., y], Some(k)));
        self.bg.set("", 0);
        let t0 = if fly && q.level > 1 { -0.6 } else { 9. };
        self.go(Scr::Map(f, t0, a, b));
    }
    pub fn news(&mut self, c: &mut Ctx, i: i32, back: bool) {
        c.audio.music(2);
        let mut f = Form::new(c, "Newspaper");
        for k in 1..=4 {
            f.show(k, k == i);
        }
        f.def.elems.iter_mut().for_each(|e| {
            if e.tex.as_deref() == Some("Newspaper5") {
                e.tex = Some(format!("Newspaper{i}"));
            }
        });
        f.fit(c, 3, 764.);
        let ep = EPISODES[i as usize - 1];
        self.bg.set(ep.0, ep.1 as usize);
        self.go(Scr::News(f, back));
    }
    pub fn shop(&mut self, c: &mut Ctx) {
        c.audio.music(1);
        let Some(q) = self.q.as_mut() else { return };
        if (0..16).all(|i| tiers_open(i, q.level) == 0) {
            return self.level(c); // на первом уровне покупать ещё нечего
        }
        q.stage = Stage::Shop;
        self.store.save_quest(q);
        self.bg.set("", 0);
        let s = Shop::new(c, q);
        self.go(Scr::Shop(s));
        let set = &mut self.store.settings;
        if set.tutorial && !std::mem::replace(&mut set.seen[5], true) && !self.auto {
            self.store.save_profile();
            let t = c.s("TUTORIALSHOP");
            self.msg(c, "Магазин", &t, 100, Act::None);
        }
    }
    pub fn level(&mut self, c: &mut Ctx) {
        c.audio.music(0);
        let Some(q) = self.q.as_mut() else { return };
        q.stage = Stage::Level;
        self.store.save_quest(q);
        let (s, lit) = scene(q.level);
        self.bg.set(s, lit);
        let mut g = Game::new(c, q, &self.store.settings);
        g.auto = self.auto;
        self.go(Scr::Level(Box::new(g)));
    }
    pub fn mini(&mut self, c: &mut Ctx) {
        let Some(q) = self.q.as_ref() else { return };
        let done = q.level - 1;
        let Some((num, kind, tier)) = bonus_after(done) else { return self.map(c, true) };
        c.audio.music(3);
        let (s, lit) = scene(done);
        self.bg.set(s, lit + 1);
        let mut m = MiniGame::new(c, num, kind, tier);
        m.auto = self.auto;
        self.go(Scr::Mini(Box::new(m)));
    }
    /// После статистики (и бонус-уровня): газета в конце эпизода или карта.
    fn after_level(&mut self, c: &mut Ctx) {
        let Some(q) = self.q.as_ref() else { return self.menu(c) };
        let (ep, n) = episode_of(q.level);
        if n == 1 && ep > 1 { self.news(c, ep as i32 - 1, false) } else { self.map(c, true) }
    }

    fn won(&mut self, c: &mut Ctx, g: &Game) {
        let Some(q) = self.q.as_mut() else { return };
        let s = &g.s;
        q.active = None;
        // помощь убавляем, только если времени осталось с большим запасом
        if s.time_left > (s.time_left + s.elapsed) * 0.45 {
            q.ease = q.ease.saturating_sub(1);
        }
        q.add_score(s.score + 5000);
        q.stars += 1 + s.stars;
        q.no_loss += 1;
        q.no_hint = if s.hint_used { 0 } else { q.no_hint + 1 };
        q.max_combo = q.max_combo.max(s.max_combo);
        q.killed += s.killed;
        q.totems_used += s.totems;
        q.bonuses_used += s.bonuses;
        let done = q.level;
        let place = self.store.update_score(q.recorded, q.score);
        q.recorded = q.score;
        let best = self.store.level_best(done, s.score, s.elapsed);
        self.sum = Summary {
            level: done,
            score: s.score,
            time: s.elapsed,
            row: [s.max_combo, s.killed, s.totems, s.bonuses],
            best,
            mini: None,
        };
        let new = self.store.award(reached(q, Some(s.time_left), place, done == LAST_LEVEL));
        self.popups.extend(new);
        if done == LAST_LEVEL {
            if !q.hard {
                self.store.settings.veteran = true;
            }
            self.store.save_profile();
            self.store.delete_quest();
            self.finished = true;
        } else {
            q.level += 1;
            q.stage = if bonus_after(done).is_some() { Stage::Bonus } else { Stage::Map };
            self.store.save_quest(q);
        }
        let (sc, lit) = scene(done);
        self.bg.set(sc, lit);
        self.bg.light_next();
        let mut f = Form::new(c, "Background");
        f.def.pos[2] = -30.;
        self.go(Scr::Light(f));
        self.fade = 0.5;
    }

    fn lost(&mut self, c: &mut Ctx, g: &Game) {
        let Some(q) = self.q.as_mut() else { return };
        q.active = None;
        q.no_loss = 0;
        if !q.hard {
            q.ease += 1;
        }
        q.max_combo = q.max_combo.max(g.s.max_combo);
        if g.s.hint_used {
            q.no_hint = 0;
        }
        q.lives -= 1;
        if q.lives > 0 {
            let more = if q.hard { "" } else { "\n\nВ этот раз времени будет чуть больше." };
            let (t, m) = (c.s("LIFELOST"), c.s("TIMEUPMSG") + more);
            self.shop(c);
            if !self.auto {
                self.msg(c, &t, &m, 100, Act::None);
            }
        } else {
            let mut back = self.store.load_episode().unwrap_or_else(|| Quest { hard: q.hard, ..Default::default() });
            back.lives = min_lives(back.level).max(back.lives);
            back.active = None;
            back.recorded = q.recorded;
            back.ease = q.ease + !q.hard as u32;
            // наградные счётчики не откатываем
            back.max_combo = back.max_combo.max(q.max_combo);
            back.frenzies = back.frenzies.max(q.frenzies);
            back.no_loss = 0;
            let (e, n) = episode_of(back.level);
            self.q = Some(back);
            let t = c.s("NOMORELIVES");
            let m = fmt(&c.s("NOMORELIVESMSG").replace("еще ра.", "еще раз."), &[&e.to_string(), &n.to_string()]);
            self.map(c, false);
            if !self.auto {
                self.msg(c, &t, &m, 100, Act::None);
            }
        }
    }

    // --------------------------------------------------------- модальные окна

    fn push(&mut self, c: &Ctx, k: Kind, form: &str) {
        let mut f = Form::new(c, form);
        if let Kind::Options = k {
            let o = &self.store.opt;
            f.id(231, |e| e.value = o.sound);
            f.id(232, |e| e.value = o.music);
            f.id(233, |e| e.checked = o.fullscreen);
            f.id(234, |e| e.checked = o.hq);
            f.id(235, |e| (e.checked, e.disabled) = (true, true));
            f.id(236, |e| e.checked = o.wide);
        }
        self.modals.push(Modal { k, f });
    }
    fn msg(&mut self, c: &Ctx, title: &str, text: &str, buttons: i32, act: Act) {
        let mut f = Form::new(c, "MsgBox");
        for g in 100..=104 {
            f.show(g, g == buttons);
        }
        let text = text.trim_matches('\n');
        f.text(1, title);
        f.text(2, text);
        let th = if title.is_empty() { 0. } else { c.text_h(title, 480., ts(2, 1., WHITE4, Align::Center)) + 14. };
        let h = c.text_h(text, 480., ts(0, 1., WHITE4, Align::Center));
        let top = 48. + ((296. - th - h) * 0.4).max(0.);
        f.group(1, |e| e.pos[1] = top);
        f.group(2, |e| e.pos[1] = top + th);
        self.modals.push(Modal { k: Kind::Msg(act), f });
    }
    fn new_profile(&mut self, c: &Ctx, first: bool) {
        self.push(c, Kind::NewProfile { name: String::new(), err: false }, "NewProfile");
        let f = &mut self.modals.last_mut().unwrap().f;
        for g in [2, 4] {
            f.show(g, !first);
        }
        f.show(5, first);
        f.text(3, &c.s("ENTERSIZEHINT"));
    }
    fn high(&mut self, c: &Ctx) {
        self.push(c, Kind::High, "HighScores");
        let f = &mut self.modals.last_mut().unwrap().f;
        for (i, (n, s)) in self.store.scores.iter().enumerate() {
            let mine = !n.is_empty() && *n == self.store.opt.profile;
            for g in [2, 3] {
                if let Some(e) = f.nth(g, i) {
                    e.text = Some(if g == 2 { n.clone() } else { spaced(*s) });
                    if mine {
                        e.text_color = Some(rgba(255, 170, 90, 255));
                    }
                }
            }
        }
    }
    fn trophies(&mut self, c: &Ctx) {
        self.push(c, Kind::Trophies, "Trophies");
        let have = self.store.trophies;
        let f = &mut self.modals.last_mut().unwrap().f;
        f.show(0, false);
        f.show(1, false);
        f.def.elems.retain(|e| e.tex.as_deref() != Some("White"));
        for (i, h) in have.iter().enumerate() {
            let g = 200 + i as i32;
            f.show(g, false);
            if *h > 0 {
                if let Some(e) = f.nth(g, *h as usize - 1) {
                    e.hidden = false;
                }
            }
        }
    }
    fn profile_rows(&self, c: &Ctx) -> Vec<String> {
        let mut v = vec![c.s("CREATENEWPLAYER")];
        v.extend(self.store.profiles());
        v
    }

    fn update_modal(&mut self, c: &mut Ctx) {
        let Some(mut m) = self.modals.pop() else { return };
        let id = m.f.update(c);
        let (ok, esc) = (c.inp.enter, c.inp.esc);
        let mut keep = true;
        match &mut m.k {
            Kind::Options => {
                let f = &m.f;
                let e = |i: i32| f.def.elems.iter().find(|e| e.id == i).map_or((0., false), |e| (e.value, e.checked));
                let o = &mut self.store.opt;
                (o.sound, o.music) = (e(231).0, e(232).0);
                (o.hq, o.wide) = (e(234).1, e(236).1);
                if id == Some(233) {
                    o.fullscreen = e(233).1;
                    set_fullscreen(o.fullscreen);
                }
                self.apply_options(c);
                if id == Some(231) && !c.inp.down {
                    c.sfx("Click");
                }
                if id == Some(230) || ok || esc {
                    self.store.save_options();
                    keep = false;
                }
            }
            Kind::Profiles { scroll, sel } => {
                let rows = self.profile_rows(c);
                *sel = (*sel).min(rows.len() - 1);
                let max = rows.len().saturating_sub(6);
                match id {
                    Some(183) => *scroll = scroll.saturating_sub(1),
                    Some(184) => *scroll = (*scroll + 1).min(max),
                    Some(i @ 185..=190) => *sel = (*scroll + i as usize - 185).min(rows.len() - 1),
                    Some(182) if *sel > 0 => {
                        let n = rows[*sel].clone();
                        let t = fmt(&c.s("DELETEPROFILEWARNING"), &[&n]);
                        self.modals.push(m);
                        return self.msg(c, "", &t, 102, Act::Delete(n));
                    }
                    _ => {}
                }
                *scroll = (*scroll).min(max);
                for i in 0..6 {
                    let r = rows.get(*scroll + i);
                    let on = *scroll + i == *sel;
                    m.f.id(185 + i as i32, |e| {
                        e.hidden = r.is_none();
                        e.text = r.cloned();
                        e.checked = on;
                    });
                }
                let (s, x) = (*scroll, *sel);
                m.f.id(183, |e| e.disabled = s == 0);
                m.f.id(184, |e| e.disabled = s >= max);
                m.f.id(182, |e| e.disabled = x == 0);
                if id == Some(180) || ok {
                    if x == 0 {
                        self.modals.push(m);
                        return self.new_profile(c, false);
                    }
                    self.store.select(&rows[x]);
                    self.menu(c);
                    keep = false;
                } else if id == Some(181) || esc {
                    self.menu(c);
                    keep = false;
                }
            }
            Kind::NewProfile { name, err } => {
                for ch in std::mem::take(&mut c.chars) {
                    if valid_char(ch) && name.chars().count() < 12 && !(ch == ' ' && name.is_empty()) {
                        name.push(ch);
                        *err = false;
                    }
                }
                if c.inp.back {
                    name.pop();
                    *err = false;
                }
                let cur = if (self.t * 2.) as i32 % 2 == 0 { "|" } else { " " };
                m.f.text(1, &format!("{name}{cur}"));
                if !*err {
                    m.f.text(3, &c.s("ENTERSIZEHINT"));
                }
                if id == Some(195) || ok {
                    let n = name.trim().to_string();
                    let dup = self.store.profiles().iter().any(|p| p.to_lowercase() == n.to_lowercase());
                    if n.is_empty() || dup {
                        *err = true;
                        c.sfx("Wrong");
                        m.f.text(3, &c.s(if dup { "NAMEENTERERROR1" } else { "NAMEENTERERROR2" }));
                    } else {
                        self.store.create(&n);
                        self.modals.clear();
                        self.menu(c);
                        return;
                    }
                } else if (id == Some(196) || esc) && !self.store.profiles().is_empty() {
                    keep = false;
                }
            }
            Kind::Help => match id {
                Some(272) => help_page(&mut m.f, 2),
                Some(271) => help_page(&mut m.f, 1),
                Some(270) => keep = false,
                _ if esc || ok => keep = false,
                _ => {}
            },
            Kind::High => keep = !(id == Some(250) || ok || esc),
            Kind::Trophies => {
                let hov = (0..9).find(|i| m.f.nth(100 + i, 0).map(|e| e.pos).is_some_and(|p| {
                    let d = if *i == 0 { [322., 194., 380., 380.] } else { [p[0], p[1], 110., 110.] };
                    inside(c.inp.m, d)
                }));
                // подсказка: полученная ступень или первая ожидаемая
                m.f.show(1, hov.is_some());
                if let Some(i) = hov {
                    let have = self.store.trophies[i as usize];
                    let (n, d) = c.trophies.get(trophy_index(i as usize, have.max(1))).cloned().unwrap_or_default();
                    let head = if have > 0 { n } else { format!("Ещё не получено:\n{n}") };
                    m.f.nth(1, 0).unwrap().text = Some(format!("{head}\n{d}"));
                    let at = c.inp.m;
                    let x = if at.x > 512. { at.x - 330. } else { at.x + 20. };
                    let y = (at.y - 60.).clamp(10., 610.);
                    let base = m.f.nth(1, 1).map_or([0.; 3], |e| e.pos);
                    let (dx, dy) = (x.clamp(4., 700.) - base[0], y - base[1]);
                    m.f.group(1, |e| {
                        e.pos[0] += dx;
                        e.pos[1] += dy;
                    });
                }
                keep = !(id == Some(260) || ok || esc);
            }
            Kind::Pause => match id {
                Some(162) => {
                    self.modals.push(m);
                    return self.push(c, Kind::Options, "Options");
                }
                Some(161) => {
                    self.save();
                    self.menu(c);
                    keep = false;
                }
                Some(160) => keep = false,
                _ if esc => keep = false,
                _ => {}
            },
            Kind::StartQuest => match id {
                Some(211) => {
                    self.resume(c);
                    keep = false;
                }
                _ if ok => {
                    self.resume(c);
                    keep = false;
                }
                Some(210) => {
                    let t = c.s("QUESTWILLLOST");
                    return self.msg(c, "", &t, 102, Act::NewGame);
                }
                Some(212) => keep = false,
                _ if esc => keep = false,
                _ => {}
            },
            Kind::Msg(act) => {
                let act = act.clone();
                let single = matches!(act, Act::None);
                let yes = matches!(id, Some(200) | Some(202)) || ok;
                let no = matches!(id, Some(201) | Some(203)) || esc;
                if yes || (no && single) {
                    match act {
                        Act::Delete(n) => {
                            self.store.delete(&n);
                            self.modals.clear();
                            self.menu(c);
                            if !self.store.profiles().is_empty() {
                                self.open_profiles(c);
                            }
                            return;
                        }
                        Act::NewGame => return self.ask_hard(c),
                        Act::Hard => self.start_new(c, true),
                        Act::LeaveShop => self.level(c),
                        Act::None => {}
                    }
                    return;
                }
                if no {
                    if act == Act::Hard {
                        self.start_new(c, false);
                    }
                    return;
                }
            }
        }
        if keep {
            self.modals.push(m);
        }
    }
    fn ask_hard(&mut self, c: &mut Ctx) {
        if self.store.settings.veteran {
            let t = c.s("HARDQUESTION");
            self.msg(c, "", &t, 102, Act::Hard);
        } else {
            self.start_new(c, false);
        }
    }
    fn open_profiles(&mut self, c: &mut Ctx) {
        let rows = self.profile_rows(c);
        let sel = rows.iter().position(|r| *r == self.store.opt.profile).unwrap_or(0);
        self.push(c, Kind::Profiles { scroll: sel.saturating_sub(5), sel }, "Profiles");
        let hidden = self.modals.last_mut().unwrap();
        for (i, id) in (185..=190).enumerate() {
            let r = rows.get(sel.saturating_sub(5) + i);
            let on = sel.saturating_sub(5) + i == sel;
            hidden.f.id(id, |e| {
                e.hidden = r.is_none();
                e.text = r.cloned();
                e.checked = on;
            });
        }
    }

    // --------------------------------------------------------- кадр

    pub fn update(&mut self, c: &mut Ctx) {
        self.t += c.dt;
        self.fade = (self.fade - c.dt * 2.8).max(0.);
        if !self.popups.is_empty() && !matches!(self.scr, Scr::Level(_) | Scr::Light(_)) {
            if self.popup_t == 0. {
                c.sfx("Trophy");
            }
            self.popup_t += c.dt;
            if self.popup_t > 4.5 {
                self.popup_t = 0.;
                self.popups.pop_front();
            }
        }
        let full = self.store.opt.fullscreen;
        self.winbox.id(280, |e| e.hidden = !full);
        let exit = self.winbox.update(c) == Some(280);
        let tip = if self.winbox.hover().is_some() { "Сохранить и выйти" } else { "" };
        self.winbox.id(280, |e| e.text = Some(tip.into()));
        if exit {
            self.save_all();
            self.quit = true;
            return;
        }
        let any = c.inp.pressed || c.inp.key || c.inp.enter || c.inp.esc || c.inp.space || self.auto;
        if !self.modals.is_empty() {
            self.bg.update(c);
            return self.update_modal(c);
        }
        self.bg.update(c);
        if let Scr::Level(g) = &mut self.scr {
            // автосохранение уровня на случай выключения света
            self.save_t += c.dt;
            if self.save_t > 15. && g.idle() && !self.auto {
                self.save_t = 0.;
                if let Some(q) = self.q.as_mut() {
                    q.active = g.snapshot();
                    self.store.save_quest(q);
                    q.active = None;
                }
            }
        }
        match &mut self.scr {
            Scr::Menu(f) => match f.update(c) {
                Some(1) => {
                    if self.store.opt.profile.is_empty() {
                        self.new_profile(c, true);
                    } else if let Some(q) = self.store.load_quest() {
                        self.push(c, Kind::StartQuest, "StartQuest");
                        let (e, n) = episode_of(q.level);
                        let d = c.s(if q.hard { "HARD" } else { "NORMAL" });
                        let f = &mut self.modals.last_mut().unwrap().f;
                        f.text(1, &format!("{e}-{n}\n{d}"));
                        // заголовок длиннее окна — чуть уменьшаем, чтобы не переносился
                        f.def.elems[0].char_size = Some([0.8, 0.9]);
                    } else {
                        self.ask_hard(c);
                    }
                }
                Some(2) => {
                    self.store.save_options();
                    self.quit = true;
                }
                Some(3) => self.push(c, Kind::Options, "Options"),
                Some(4) => {
                    self.push(c, Kind::Help, "Help");
                    help_page(&mut self.modals.last_mut().unwrap().f, 1);
                }
                Some(5) => self.high(c),
                Some(6) => self.open_profiles(c),
                _ => {}
            },
            Scr::Intro(f, page) => {
                if any && self.fade <= 0. {
                    *page += 1;
                    if *page == 1 {
                        f.nth(1, 0).unwrap().hidden = true;
                        f.nth(1, 1).unwrap().hidden = false;
                        c.sfx("Click");
                    } else {
                        self.map(c, false);
                    }
                }
            }
            Scr::Map(f, t, ..) => {
                *t += c.dt;
                if *t > 1. && *t - c.dt <= 1. {
                    c.sfx("Drop");
                }
                let mut id = f.update(c);
                if self.auto || c.inp.enter || c.inp.space {
                    id = Some(150);
                }
                match id {
                    Some(150) => self.shop(c),
                    Some(151) => {
                        self.save();
                        self.menu(c);
                    }
                    Some(i @ 152..=155) => self.news(c, i - 151, true),
                    Some(159) => self.trophies(c),
                    _ if c.inp.esc => {
                        self.save();
                        self.menu(c);
                    }
                    _ => {}
                }
            }
            Scr::News(_, back) => {
                let b = *back;
                if any && self.fade <= 0. {
                    self.map(c, !b);
                }
            }
            Scr::Shop(s) => {
                let Some(q) = self.q.as_mut() else { return };
                let mut ev = s.update(c, q);
                if self.auto {
                    while let Some(i) = (0..16).filter(|i| q.upgrades[*i] < tiers_open(*i, q.level)).min_by_key(|i| q.upgrades[*i]) {
                        if !q.buy(i) {
                            break;
                        }
                    }
                    ev = Some(ShopEv::Next);
                }
                match ev {
                    Some(ShopEv::Menu) => {
                        self.save();
                        self.menu(c);
                    }
                    Some(ShopEv::Next) => {
                        if q.can_spend() {
                            let t = c.s("STILLHAVESTARS");
                            self.msg(c, "", &t, 102, Act::LeaveShop);
                        } else {
                            self.level(c);
                        }
                    }
                    None => {}
                }
            }
            Scr::Level(g) => {
                let Some(q) = self.q.as_mut() else { return };
                match g.update(c, q, &mut self.store.settings) {
                    Some(Ev::Menu) => self.push(c, Kind::Pause, "GameMenu"),
                    Some(ev) => {
                        let Scr::Level(g) = std::mem::replace(&mut self.scr, Scr::Menu(Form::new(c, "MainMenu"))) else { return };
                        if ev == Ev::Won { self.won(c, &g) } else { self.lost(c, &g) }
                    }
                    None => {}
                }
            }
            Scr::Light(_) => {
                if any && self.fade <= 0. {
                    let last = self.sum.level == LAST_LEVEL || self.sum.level == 29;
                    if self.bg.busy() {
                        self.bg.skip();
                    } else if last && self.bg.finale.is_none() {
                        self.bg.finale(c);
                    } else {
                        self.stats(c);
                    }
                }
            }
            Scr::Stats(f) => {
                let ok = f.update(c) == Some(20) || c.inp.enter || c.inp.space || c.inp.esc || self.auto;
                if ok && self.fade <= 0. {
                    if self.sum.mini.is_some() {
                        self.after_level(c);
                    } else if self.sum.level == LAST_LEVEL {
                        c.audio.music(2);
                        c.sfx("Win");
                        let mut f = Form::new(c, "Win");
                        f.fit(c, 3, 764.);
                        self.go(Scr::Win(f));
                    } else if bonus_after(self.sum.level).is_some() {
                        self.mini(c);
                    } else {
                        self.after_level(c);
                    }
                }
            }
            Scr::Mini(m) => match m.update(c) {
                Some(MiniEv::Menu) => self.push(c, Kind::Pause, "GameMenu"),
                Some(MiniEv::Done(won)) => {
                    let Some(q) = self.q.as_mut() else { return };
                    if won {
                        q.stars += 1;
                        q.bonus_won += 1;
                    }
                    q.stage = Stage::Map;
                    self.store.save_quest(q);
                    let r = reached(q, None, None, false);
                    self.popups.extend(self.store.award(r));
                    self.sum.mini = Some(won);
                    self.stats(c);
                }
                None => {}
            },
            Scr::Win(_) => {
                if any && self.fade <= 0. {
                    let hard = self.q.as_ref().is_some_and(|q| q.hard);
                    self.menu(c);
                    if !self.auto {
                        self.high(c);
                        let t = c.s("GOTHIGHSCORE");
                        if !hard {
                            let h = c.s("HARDUNLOCKED");
                            self.msg(c, "Поздравляем!", &h, 100, Act::None);
                        } else {
                            self.msg(c, "", &t, 100, Act::None);
                        }
                    }
                }
            }
        }
    }

    fn stats(&mut self, c: &mut Ctx) {
        let mut f = Form::new(c, "Statistics");
        let s = &self.sum;
        if let Some(won) = s.mini {
            for g in (5..=13).chain(100..=103).chain(200..=203).chain(300..=303) {
                f.show(g, false);
            }
            f.text(1, "Бонус-уровень:");
            f.text(2, if won { "пройден!" } else { "не пройден" });
            f.text(3, "Золотые Звезды:");
            f.text(4, if won { "+1" } else { "0" });
            for g in 1..=4 {
                f.group(g, |e| e.pos[1] += 150.);
            }
        } else if let Some(q) = &self.q {
            f.text(2, &spaced(s.score));
            f.text(3, "Бонус за уровень:");
            f.text(4, "5 000");
            f.text(6, &mmss(s.time));
            f.text(8, &spaced(s.best.0.0));
            f.text(9, &s.best.0.1);
            f.text(11, &mmss(s.best.1.0));
            f.text(12, &s.best.1.1);
            f.text(102, "Использовано тотемов");
            let tot = [q.max_combo, q.killed, q.totems_used, q.bonuses_used];
            f.show(13, false);
            for i in 0..4 {
                f.text(200 + i, &spaced(s.row[i as usize] as i64));
                f.text(300 + i, &spaced(tot[i as usize] as i64));
                f.group(100 + i, |e| e.note_w = Some(250.));
                // в русской версии подписи шире — сдвигаем числа правее
                f.group(200 + i, |e| (e.pos[0], e.size[0]) = (340., 110.));
                f.group(300 + i, |e| (e.pos[0], e.size[0]) = (450., 140.));
            }
        }
        self.go(Scr::Stats(f));
        self.fade = 0.4;
    }

    pub fn draw(&mut self, c: &mut Ctx) {
        self.bg.draw(c);
        match &mut self.scr {
            Scr::Menu(f) => f.draw(c),
            Scr::Intro(f, _) => f.draw(c),
            Scr::Map(f, t, a, b) => {
                f.draw(c);
                // флажок перелетает на следующую отметку по дуге
                let k = t.clamp(0., 1.);
                let p = a.lerp(*b, smooth(k)) + vec2(11.5, -10.5);
                let jump = 24. * 4. * k * (1. - k);
                let sh = p + vec2(9., 32.) + vec2(0.5, 1.) * jump * 0.5;
                c.img("gemprogress", [4., 164., 84., 234.], [sh.x - 12., sh.y - 46., 80., 70.], -14., Blend::Mul, WHITE4);
                c.img("gemprogress", [88., 162., 144., 224.], [p.x - 2., p.y - 38. - jump, 56., 62.], -15., Blend::Alpha, WHITE4);
                let Some(q) = &self.q else { return };
                if q.level == 1 {
                    let t = "Экспедиция начинается!\n\nСобирайте кристаллы, зажигайте древние светильники и следуйте за Эмили к сокровищам Монтесумы.";
                    c.text(t, 622., 90., 334., -13., ts(0, 1., WHITE4, Align::Center));
                }
            }
            Scr::News(f, _) | Scr::Win(f) => {
                c.rect([0., 0., W, H], 20., Blend::Alpha, [0., 0., 0., 0.55]);
                f.draw(c);
            }
            Scr::Shop(s) => {
                if let Some(q) = &self.q {
                    s.draw(c, q);
                }
            }
            Scr::Level(g) => g.draw(c),
            Scr::Mini(m) => m.draw(c),
            Scr::Light(f) => {
                if !self.bg.busy() {
                    let k = 0.85 + 0.15 * (self.t * 3.).sin();
                    f.group(1, |e| e.text_color = Some([1., 1., 0.4, k]));
                    f.draw(c);
                }
            }
            Scr::Stats(f) => {
                f.draw(c);
                if self.sum.mini.is_none() {
                    let (x, y) = (332., 32. + 394.);
                    c.text("Уровень", x + 340., y, 110., -32., ts(0, 0.9, YELLOW4, Align::Center));
                    c.text("Всего", x + 450., y, 140., -32., ts(0, 0.9, YELLOW4, Align::Center));
                }
            }
        }
        let n = self.modals.len();
        for (i, m) in self.modals.iter().enumerate() {
            c.zbase = -1000. * (i as f32 + 1.);
            if matches!(m.k, Kind::Trophies) {
                shop_backdrop(c, self.t, 10. - 300.);
            } else if i + 1 == n && !matches!(m.k, Kind::Help) {
                c.rect([0., 0., W, H], 40., Blend::Alpha, [0., 0., 0., 0.35]);
            }
            m.f.draw(c);
        }
        c.zbase = -20000.;
        if let Some(&i) = self.popups.front().filter(|_| self.popup_t > 0.) {
            let t = self.popup_t;
            let k = smooth(t / 0.6) * smooth((4.5 - t) / 0.5);
            c.off = vec2(0., (1. - k) * 190.);
            let p = vec2(288., 590.);
            draw_frame(c, &["WinCorners".into(), "WinSides".into(), "WinBack".into()], p, [448., 168.], 0.);
            let (cat, tier) = (0..9usize)
                .flat_map(|cat| (1..=3u8).map(move |t| (cat, t)))
                .find(|(cat, t)| trophy_index(*cat, *t) == i)
                .unwrap_or((0, 1));
            let tf = c.forms.get("trophies").cloned().unwrap_or_default();
            if let Some(e) = tf.elems.iter().filter(|e| e.group == 200 + cat as i32).nth(tier as usize - 1) {
                if let Some(s) = e.states.get("normal") {
                    let sc = (120. / e.size[0].max(e.size[1])).min(1.);
                    let sz = vec2(e.size[0], e.size[1]) * sc;
                    c.glow("halo1", p + vec2(90., 84.), 190., self.t, -1., rgba(255, 220, 120, 200));
                    c.spr("trophies", [s[0], s[1], s[4], s[5]], p + vec2(90., 84.), sz, 0., -2., Blend::Alpha, WHITE4);
                }
            }
            let (name, desc) = c.trophies.get(i).cloned().unwrap_or_default();
            let head = c.s("GOTTROPHY");
            c.text(&head, p.x + 156., p.y + 34., 262., -2., ts(0, 0.95, YELLOW4, Align::Center));
            c.text(&name, p.x + 156., p.y + 62., 262., -2., ts(0, 1., WHITE4, Align::Center));
            c.text(&desc, p.x + 156., p.y + 62. + c.text_h(&name, 262., ts(0, 1., WHITE4, Align::Center)), 262., -2., ts(0, 0.8, [1., 1., 1., 0.8], Align::Center));
            c.off = Vec2::ZERO;
        }
        c.zbase = -30000.;
        if self.fade > 0. {
            c.rect([0., 0., W, H], 0., Blend::Alpha, [0., 0., 0., smooth(self.fade)]);
        }
        if self.store.opt.fullscreen {
            self.winbox.draw(c);
        }
        c.zbase = 0.;
    }

    // --------------------------------------------------------- отладка

    /// Открывает экран по имени: `menu`, `level7`, `shop12`, `map20`, `mini3`, `news2`, `light5` …
    pub fn debug_open(&mut self, c: &mut Ctx, name: &str) {
        let split = name.find(|ch: char| ch.is_ascii_digit()).unwrap_or(name.len());
        let (what, n) = (&name[..split], name[split..].parse::<u32>().unwrap_or(1));
        if self.store.opt.profile.is_empty() {
            self.store.create("Мама");
        }
        self.store.settings.seen = [true; 16];
        self.modals.clear();
        let lvl = n.clamp(1, LAST_LEVEL);
        let up: [u8; 16] = std::array::from_fn(|i| tiers_open(i, lvl));
        let q = Quest { level: lvl, stars: 5, upgrades: up, score: lvl as i64 * 37_450, ..Default::default() };
        self.q = Some(q);
        match what {
            "level" => self.level(c),
            "tut" => {
                self.store.settings.seen = [false; 16];
                self.q.as_mut().unwrap().upgrades = [0; 16];
                self.level(c);
            }
            "first" => {
                self.q.as_mut().unwrap().upgrades = [0; 16];
                self.shop(c);
            }
            "shop" => {
                let q = self.q.as_mut().unwrap();
                q.upgrades.iter_mut().skip(1).step_by(3).for_each(|u| *u = 0);
                self.shop(c);
            }
            "map" => self.map(c, true),
            "mini" => {
                let l = (1..=41).find(|l| bonus_after(*l).is_some_and(|b| b.0 == n)).unwrap_or(5);
                self.q.as_mut().unwrap().level = l + 1;
                self.mini(c);
            }
            "news" => self.news(c, n as i32, true),
            "intro" => {
                self.start_new(c, false);
            }
            "win" => {
                let mut f = Form::new(c, "Win");
                f.fit(c, 3, 764.);
                self.bg.set("Treasury", 12);
                self.go(Scr::Win(f));
            }
            "light" | "finale" | "stats" => {
                self.sum = Summary { level: lvl, score: 12_350, time: 187., row: [5, 214, 3, 9], best: ((15_000, "Мама".into()), (160., "Мама".into())), mini: None };
                let (s, lit) = scene(lvl);
                self.bg.set(s, lit);
                self.bg.light_next();
                self.go(Scr::Light(Form::new(c, "Background")));
                if what == "finale" {
                    self.bg.skip();
                    self.bg.finale(c);
                } else if what == "stats" {
                    self.stats(c);
                }
            }
            "resume" => {
                self.save_all();
                self.menu(c);
                self.resume(c);
            }
            "options" => self.push(c, Kind::Options, "Options"),
            "help" => {
                self.push(c, Kind::Help, "Help");
                help_page(&mut self.modals.last_mut().unwrap().f, n as i32);
            }
            "high" => self.high(c),
            "trophies" => {
                self.store.trophies = [2, 1, 2, 3, 0, 1, 2, 1, 3];
                self.trophies(c);
            }
            "popup" => {
                self.popups.push_back(n as usize);
            }
            "profiles" => self.open_profiles(c),
            "newprofile" => self.new_profile(c, true),
            "pause" => self.push(c, Kind::Pause, "GameMenu"),
            "msg" => {
                let t = c.s("TUTORIALSHOP");
                self.msg(c, "Магазин", &t, 100, Act::None);
            }
            _ => self.menu(c),
        }
        self.fade = 0.;
    }
    pub fn debug_game(&mut self) -> Option<&mut Game> {
        if let Scr::Level(g) = &mut self.scr { Some(g) } else { None }
    }
    /// Прямой старт кампании автопилотом.
    pub fn debug_campaign(&mut self, c: &mut Ctx, from: u32) {
        self.auto = true;
        if self.store.opt.profile.is_empty() {
            self.store.create("Авто");
        }
        self.modals.clear();
        self.start_new(c, false);
        if from > 1 {
            let q = self.q.as_mut().unwrap();
            q.level = from;
            q.stars = from - 1;
            self.store.save_episode(q);
            self.map(c, false);
        }
    }
    pub fn debug_status(&self) -> String {
        let q = self.q.as_ref().map(|q| format!("ур.{} жизней {} очки {} звёзд {} бонусов {}", q.level, q.lives, q.score, q.stars, q.bonus_won));
        let s = match &self.scr {
            Scr::Menu(_) => "меню",
            Scr::Intro(..) => "вступление",
            Scr::Map(..) => "карта",
            Scr::News(..) => "газета",
            Scr::Shop(_) => "магазин",
            Scr::Level(_) => "уровень",
            Scr::Light(_) => "свет",
            Scr::Stats(_) => "итоги",
            Scr::Mini(_) => "бонус",
            Scr::Win(_) => "победа",
        };
        format!("{s}: {}", q.unwrap_or_default())
    }
}

fn help_page(f: &mut Form, p: i32) {
    f.show(1, p == 1);
    f.show(2, p == 2);
    // этот абзац продолжается под картинкой: шестая строка не должна на него наехать
    f.def.elems.iter_mut().filter(|e| e.text.as_ref().is_some_and(|t| t.starts_with("В течение"))).for_each(|e| e.interval = Some(0.88));
    f.def.elems.iter_mut().for_each(|e| {
        if let Some(t) = e.tex.as_mut().filter(|t| t.starts_with("HelpPage") && !t.ends_with('a')) {
            *t = format!("helppage{p}");
        }
    });
}
