//! Чистая логика поля 8×8: ряды, ходы, взрывы бонусов, падение, перемешивание, формулы.

use crate::ctx::Rng;
use crate::parse::LvlDef;
use serde::{Deserialize, Serialize};

pub const N: usize = 8;
pub const STEEL: u8 = 7;
pub const CELL: f32 = 83.;
pub type P = (usize, usize); // (столбец, строка)

pub const TNT: u8 = 0;
pub const TIME: u8 = 1;
pub const FLASH: u8 = 2;
pub const ADVISER: u8 = 3;
pub const SCORE: u8 = 4;
pub const SOLID: u8 = 5;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Att {
    None,
    Gem,
    Bonus(u8, u8),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Tok {
    pub kind: u8,
    pub lock: u8,
    pub att: Att,
    /// Смещение от своей клетки по вертикали, пикселей (при падении < 0).
    #[serde(skip)]
    pub y: f32,
    #[serde(skip)]
    pub vy: f32,
}

impl Tok {
    pub fn new(kind: u8) -> Tok {
        Tok { kind, lock: 0, att: Att::None, y: 0., vy: 0. }
    }
    pub fn free(&self) -> bool {
        self.kind != STEEL && self.lock == 0
    }
}

pub struct Group {
    pub color: u8,
    pub cells: Vec<P>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Board {
    pub c: [[Option<Tok>; N]; N], // [строка][столбец]
}

/// Правила появления новых фишек на уровне.
#[derive(Clone, Debug)]
pub struct Spec {
    pub colors: Vec<u8>,
    pub steel: (f32, u32),
    pub lock: (f32, u32),
    pub gems_required: u32,
    pub max_gems: u32,
}

impl Spec {
    pub fn new(level: u32, hard: bool, gem_upg: u8, l: &LvlDef) -> Spec {
        let mult = if hard { 1.5 } else { 1. };
        let mut colors = vec![0, 2, 3, 4, 5];
        if level > 3 || hard {
            colors.push(1);
        }
        if level > 8 || hard {
            colors.push(6);
        }
        let steel = if level > 13 {
            let d = (level - 13) as f32;
            (d * 0.001 * mult + 0.005, (d * 0.1 * mult) as u32 + 1)
        } else {
            (0., 0)
        };
        let lock = if level > 5 {
            let d = (level - 5) as f32;
            (d * 0.001 * mult + 0.0025, (d * 0.075 * mult) as u32 + 1)
        } else {
            (0., 0)
        };
        let k = if hard { 1.25 } else { 1. };
        let over = |o: Option<(f32, u32)>, d| o.map_or(d, |(p, m)| (p * k, m));
        Spec {
            colors: l.set.clone().unwrap_or(colors),
            steel: over(l.steel, steel),
            lock: over(l.lock, lock),
            gems_required: l.gems_count.unwrap_or(level * 5),
            max_gems: 4 + gem_upg as u32,
        }
    }
}

/// Поддержка после неудач: +15 % времени за каждую, но не больше 20 минут.
pub fn eased_time(base: f32, ease: u32) -> f32 {
    (base * (1. + 0.15 * ease as f32)).min(base.max(1200.))
}
pub fn level_time(upg: u8) -> f32 {
    [240., 300., 330., 360., 390.][upg.min(4) as usize]
}
pub fn sand_leak(level: u32) -> f32 {
    match level {
        0..=3 => 0.065,
        4..=8 => 0.05,
        _ => 0.04,
    }
}
pub fn match_score(len: i32, combo: i32, extra: i32, frenzy: bool, mult: i32) -> i32 {
    let base = if len >= 3 { (extra + (len + combo - 3) * 2) * 50 } else { (len.max(0) + extra) * 50 };
    base * if frenzy { 2 } else { 1 } * mult
}
pub fn sand_delta(len: i32, combo: i32, extra: i32, bonuses: i32) -> f32 {
    if len < 3 {
        (len + extra).max(0) as f32 * 0.025
    } else {
        (len - 2) as f32 * combo as f32 * 0.1 + extra as f32 * 0.05 + bonuses as f32 * 0.1
    }
}
pub fn star_dust(stars: u32, hard: bool) -> f32 {
    0.1 * 0.666666f32.powi(stars as i32) * if hard { 0.5 } else { 1. }
}
pub fn combo_message(colors: usize, combo: u32) -> Option<usize> {
    let t: [u32; 4] = match colors {
        0..=5 => [5, 8, 10, 13],
        6 => [4, 6, 8, 10],
        _ => [3, 5, 7, 9],
    };
    t.iter().rposition(|x| combo == *x || (combo > t[3] && *x == t[3]))
}
pub fn score_mult(lvl: u8) -> i32 {
    [3, 5, 7, 10][lvl.min(3) as usize]
}
pub fn common_bonus(r: &mut Rng) -> u8 {
    const SET: [u8; 4] = [TNT, TIME, FLASH, SCORE];
    let b = SET[r.below(4)];
    if b == SCORE && r.f() < 0.75 { SET[r.below(4)] } else { b }
}
pub fn super_bonus(r: &mut Rng) -> u8 {
    if r.f() < 0.5 { ADVISER } else { SOLID }
}

#[derive(Default)]
pub struct Blast {
    /// Уничтоженные клетки и задержка от начала шага.
    pub kills: Vec<(P, f32)>,
    pub unlocked: Vec<P>,
    /// Сработавшие бонусы: клетка, тип, уровень, задержка, цвет фишки.
    pub bonuses: Vec<(P, u8, u8, f32, u8)>,
}

fn dirs(lvl: u8) -> &'static [(i32, i32)] {
    match lvl {
        0 => &[(0, -1)],
        1 => &[(-1, 0), (1, 0)],
        2 => &[(-1, 0), (1, 0), (0, -1)],
        _ => &[(-1, 0), (1, 0), (0, -1), (0, 1)],
    }
}
pub fn flash_dirs(lvl: u8) -> &'static [(i32, i32)] {
    dirs(lvl)
}

impl Board {
    pub fn empty() -> Board {
        Board { c: [[None; N]; N] }
    }
    pub fn at(&self, p: P) -> Option<&Tok> {
        self.c[p.1][p.0].as_ref()
    }
    pub fn at_mut(&mut self, p: P) -> Option<&mut Tok> {
        self.c[p.1][p.0].as_mut()
    }
    pub fn cells() -> impl Iterator<Item = P> {
        (0..N).flat_map(|y| (0..N).map(move |x| (x, y)))
    }
    pub fn swap(&mut self, a: P, b: P) {
        let t = self.c[a.1][a.0];
        self.c[a.1][a.0] = self.c[b.1][b.0];
        self.c[b.1][b.0] = t;
    }
    fn color(&self, x: usize, y: usize) -> Option<u8> {
        self.c[y][x].filter(|t| t.kind != STEEL).map(|t| t.kind)
    }
    pub fn gems(&self) -> u32 {
        self.count(|t| t.att == Att::Gem)
    }
    pub fn count(&self, f: impl Fn(&Tok) -> bool) -> u32 {
        Self::cells().filter(|p| self.at(*p).is_some_and(&f)).count() as u32
    }
    pub fn find(&self, f: impl Fn(&Tok) -> bool) -> Vec<P> {
        Self::cells().filter(|p| self.at(*p).is_some_and(&f)).collect()
    }

    /// Все ряды ≥3; пересекающиеся ряды одного цвета (L, T, +) объединяются.
    pub fn matches(&self) -> Vec<Group> {
        let mut out: Vec<Group> = vec![];
        for vert in [false, true] {
            for a in 0..N {
                let at = |b: usize| if vert { (a, b) } else { (b, a) };
                let mut b = 0;
                while b < N {
                    let (x, y) = at(b);
                    let Some(col) = self.color(x, y) else {
                        b += 1;
                        continue;
                    };
                    let mut e = b + 1;
                    while e < N && self.color(at(e).0, at(e).1) == Some(col) {
                        e += 1;
                    }
                    if e - b >= 3 {
                        let mut cells: Vec<P> = (b..e).map(at).collect();
                        let mut i = 0;
                        while i < out.len() {
                            if out[i].color == col && out[i].cells.iter().any(|c| cells.contains(c)) {
                                let g = out.swap_remove(i);
                                cells.extend(g.cells.into_iter().filter(|c| !cells.contains(c)).collect::<Vec<_>>());
                            } else {
                                i += 1;
                            }
                        }
                        out.push(Group { color: col, cells });
                    }
                    b = e;
                }
            }
        }
        out
    }

    fn has_line_at(&self, p: P) -> bool {
        let Some(c) = self.color(p.0, p.1) else { return false };
        let run = |dx: i32, dy: i32| {
            let mut n = 0;
            let (mut x, mut y) = (p.0 as i32 + dx, p.1 as i32 + dy);
            while (0..N as i32).contains(&x) && (0..N as i32).contains(&y) && self.color(x as usize, y as usize) == Some(c) {
                n += 1;
                x += dx;
                y += dy;
            }
            n
        };
        run(-1, 0) + run(1, 0) >= 2 || run(0, -1) + run(0, 1) >= 2
    }
    pub fn can_swap(&self, a: P, b: P) -> bool {
        self.at(a).is_some_and(|t| t.free()) && self.at(b).is_some_and(|t| t.free())
    }
    pub fn is_move(&self, a: P, b: P) -> bool {
        if !self.can_swap(a, b) {
            return false;
        }
        let mut t = self.clone();
        t.swap(a, b);
        t.has_line_at(a) || t.has_line_at(b)
    }
    pub fn moves(&self) -> Vec<(P, P)> {
        let mut out = vec![];
        for (x, y) in Self::cells() {
            if x + 1 < N && self.is_move((x, y), (x + 1, y)) {
                out.push(((x, y), (x + 1, y)));
            }
            if y + 1 < N && self.is_move((x, y), (x, y + 1)) {
                out.push(((x, y), (x, y + 1)));
            }
        }
        out
    }

    pub fn tnt_cells(p: P, r: f32) -> Vec<P> {
        Self::cells()
            .filter(|c| {
                let (dx, dy) = (c.0 as f32 - p.0 as f32, c.1 as f32 - p.1 as f32);
                dx * dx + dy * dy <= r * r
            })
            .collect()
    }

    /// Разворачивает цепную реакцию. `rows` — клетки из рядов (цепь только слетает),
    /// `hits` — прямые попадания (уничтожают всё, включая сталь и цепи).
    pub fn blast(&self, rows: &[P], hits: &[(P, f32)], r: &mut Rng) -> Blast {
        let mut b = Blast::default();
        let mut dead = [[false; N]; N];
        let mut queue: Vec<(P, f32)> = vec![];
        for &p in rows {
            match self.at(p) {
                Some(t) if t.lock > 0 => b.unlocked.push(p),
                Some(_) => queue.push((p, 0.)),
                None => {}
            }
        }
        queue.extend(hits);
        let mut i = 0;
        while i < queue.len() {
            let (p, d) = queue[i];
            i += 1;
            let Some(t) = self.at(p) else { continue };
            if std::mem::replace(&mut dead[p.1][p.0], true) {
                continue;
            }
            b.unlocked.retain(|u| *u != p);
            b.kills.push((p, d));
            let Att::Bonus(kind, lvl) = t.att else { continue };
            b.bonuses.push((p, kind, lvl, d, t.kind));
            match kind {
                TNT => {
                    let rad = [1.1, 1.5, 2.1, 2.4][lvl.min(3) as usize];
                    queue.extend(Self::tnt_cells(p, rad).into_iter().map(|c| (c, d + 0.15)));
                }
                FLASH => {
                    for &(dx, dy) in dirs(lvl) {
                        let (mut x, mut y, mut k) = (p.0 as i32 + dx, p.1 as i32 + dy, 1.);
                        while (0..8).contains(&x) && (0..8).contains(&y) {
                            queue.push(((x as usize, y as usize), d + 0.1 + k * 0.03));
                            x += dx;
                            y += dy;
                            k += 1.;
                        }
                    }
                }
                SOLID => {
                    let mut same = self.find(|o| o.kind == t.kind);
                    if lvl == 0 {
                        r.shuffle(&mut same);
                        same.truncate((same.len() * 2).div_ceil(3));
                    }
                    let mut all = same.clone();
                    if lvl >= 3 {
                        for c in &same {
                            all.extend(neighbors(*c));
                        }
                    }
                    if lvl >= 2 {
                        all.extend(self.find(|o| o.kind == STEEL));
                    }
                    queue.extend(all.into_iter().map(|c| (c, d + 0.35)));
                }
                _ => {}
            }
        }
        b
    }

    /// Свободные фишки падают вниз (сквозь столбец с запертыми), сверху досыпаются новые.
    /// Возвращает клетки новых фишек.
    pub fn collapse(&mut self, mut spawn: impl FnMut(&Board) -> Tok) -> Vec<P> {
        let mut fresh = vec![];
        for x in 0..N {
            let mut w = N as i32 - 1; // куда класть
            for y in (0..N).rev() {
                let Some(t) = self.c[y][x] else { continue };
                if t.lock > 0 {
                    continue;
                }
                while w >= 0 && self.c[w as usize][x].is_some_and(|t| t.lock > 0) {
                    w -= 1;
                }
                let wy = w as usize;
                if wy != y {
                    self.c[y][x] = None;
                    let mut t = t;
                    t.y -= (wy - y) as f32 * CELL;
                    self.c[wy][x] = Some(t);
                }
                w -= 1;
            }
            let holes: Vec<usize> = (0..N).rev().filter(|y| self.c[*y][x].is_none()).collect();
            for (k, &y) in holes.iter().enumerate() {
                let mut t = spawn(self);
                t.y = -((y + k + 1) as f32) * CELL - 20.;
                self.c[y][x] = Some(t);
                fresh.push((x, y));
            }
        }
        fresh
    }

    /// Шаг падения. Возвращает (всё стоит, сколько приземлилось в этом кадре).
    pub fn settle(&mut self, dt: f32) -> (bool, usize) {
        let (mut done, mut landed) = (true, 0);
        for row in self.c.iter_mut() {
            for t in row.iter_mut().flatten() {
                if t.y < 0. {
                    t.vy = (t.vy + 2100. * dt).min(950.);
                    t.y += t.vy * dt;
                    if t.y >= 0. {
                        t.y = 0.;
                        t.vy = 0.;
                        landed += 1;
                    } else {
                        done = false;
                    }
                }
            }
        }
        (done, landed)
    }

    /// Перемешивает незапертые фишки: без готовых рядов и минимум с одним ходом.
    pub fn shuffle(&mut self, r: &mut Rng) {
        let slots = self.find(|t| t.free());
        for _ in 0..50 {
            let mut toks: Vec<Tok> = slots.iter().map(|p| *self.at(*p).unwrap()).collect();
            r.shuffle(&mut toks);
            for (p, t) in slots.iter().zip(toks) {
                self.c[p.1][p.0] = Some(t);
            }
            // мелкие совпадения разбираем обменом, а не новой попыткой
            for _ in 0..200 {
                let Some(g) = self.matches().into_iter().next() else { break };
                let Some(a) = g.cells.iter().copied().find(|p| self.at(*p).unwrap().free()) else { break };
                let b = slots[r.below(slots.len())];
                self.swap(a, b);
            }
            if self.matches().is_empty() && !self.moves().is_empty() {
                return;
            }
        }
        self.force_move(r);
    }

    /// Крайний случай: перекрашивает фишки, пока не появится ход и не исчезнут готовые ряды.
    pub fn force_move(&mut self, r: &mut Rng) {
        let slots = self.find(|t| t.free());
        let mut colors: Vec<u8> = Self::cells().filter_map(|p| self.color(p.0, p.1)).collect();
        colors.sort();
        colors.dedup();
        if slots.is_empty() || colors.len() < 3 {
            return;
        }
        for _ in 0..5000 {
            let bad = self.matches();
            if bad.is_empty() && !self.moves().is_empty() {
                return;
            }
            let p = bad
                .iter()
                .flat_map(|g| g.cells.iter())
                .copied()
                .find(|p| self.at(*p).unwrap().free())
                .unwrap_or(slots[r.below(slots.len())]);
            self.at_mut(p).unwrap().kind = colors[r.below(colors.len())];
        }
    }

    /// Стартовая раскладка уровня.
    pub fn generate(spec: &Spec, l: &LvlDef, bonus_levels: &[u8; 6], r: &mut Rng) -> Board {
        let mut b = Board::empty();
        let mut fixed = [[false; N]; N];
        let mut map = spec.colors.clone();
        r.shuffle(&mut map);
        for (x, y) in Self::cells() {
            let ch = l.begin.map_or(b'-', |g| g[y][x]);
            let kind = match ch {
                b's' | b'S' => Some(STEEL),
                b'a'..=b'g' => Some(map[(ch - b'a') as usize % map.len()]),
                b'A'..=b'Z' => l.fixed_colors.get(&ch).copied(),
                _ => None,
            };
            fixed[y][x] = kind.is_some();
            b.c[y][x] = Some(Tok::new(kind.unwrap_or_else(|| spec.colors[r.below(spec.colors.len())])));
        }
        // убираем случайные готовые ряды, не трогая заданные клетки
        for _ in 0..5000 {
            let Some(g) = b.matches().into_iter().find(|g| g.cells.iter().any(|p| !fixed[p.1][p.0])) else { break };
            let free: Vec<P> = g.cells.into_iter().filter(|p| !fixed[p.1][p.0]).collect();
            let p = free[r.below(free.len())];
            b.at_mut(p).unwrap().kind = spec.colors[r.below(spec.colors.len())];
        }
        for p in Self::cells() {
            let g = |g: &Option<crate::parse::Grid>| g.map_or(b'-', |g| g[p.1][p.0]);
            let t = b.c[p.1][p.0].as_mut().unwrap();
            if g(&l.gems).eq_ignore_ascii_case(&b'g') {
                t.att = Att::Gem;
            }
            if let k @ b'0'..=b'5' = g(&l.bonus) {
                let k = k - b'0';
                let lv = l.bonus_level.get(&k).copied().unwrap_or(0).max(bonus_levels[k as usize]);
                t.att = Att::Bonus(k, lv);
            }
            if let k @ b'1'..=b'9' = g(&l.locks) {
                t.lock = k - b'0';
            }
        }
        // часть кристаллов видна сразу
        if l.gems.is_none() {
            let mut free = b.find(|t| t.free() && t.att == Att::None);
            r.shuffle(&mut free);
            let n = (spec.max_gems / 2).min(spec.gems_required) as usize;
            for p in free.into_iter().take(n) {
                b.at_mut(p).unwrap().att = Att::Gem;
            }
        }
        if b.moves().is_empty() {
            b.force_move(r);
        }
        b
    }
}

pub fn neighbors(p: P) -> Vec<P> {
    [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)]
        .iter()
        .map(|d| (p.0 as i32 + d.0, p.1 as i32 + d.1))
        .filter(|c| (0..8).contains(&c.0) && (0..8).contains(&c.1))
        .map(|c| (c.0 as usize, c.1 as usize))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(rows: [&str; 8]) -> Board {
        let mut b = Board::empty();
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.bytes().enumerate() {
                b.c[y][x] = match c {
                    b's' => Some(Tok::new(STEEL)),
                    b'.' => None,
                    _ => Some(Tok::new(c - b'0')),
                };
            }
        }
        b
    }
    // поле без рядов
    const CALM: [&str; 8] =
        ["01230123", "23012301", "01230123", "23012301", "01230123", "23012301", "01230123", "23012301"];

    #[test]
    fn finds_lines_and_merges_shapes() {
        assert!(board(CALM).matches().is_empty());
        let mut r = CALM;
        r[7] = "55552301";
        let g = board(r).matches();
        assert_eq!((g.len(), g[0].cells.len(), g[0].color), (1, 4, 5));
        // буква L
        r[5] = "53012301";
        r[6] = "51230123";
        r[7] = "55512301";
        let g = board(r).matches();
        assert_eq!((g.len(), g[0].cells.len()), (1, 5));
        // сталь рядов не образует
        r = CALM;
        r[0] = "sss30123";
        assert!(board(r).matches().is_empty());
    }

    #[test]
    fn swap_rules() {
        let mut r = CALM;
        r[6] = "01530123";
        r[7] = "55012301";
        let mut b = board(r);
        assert!(b.is_move((2, 6), (2, 7)));
        b.at_mut((2, 6)).unwrap().lock = 1;
        assert!(!b.is_move((2, 6), (2, 7)));
    }

    #[test]
    fn formulas() {
        assert_eq!(match_score(3, 1, 0, false, 1), 100);
        assert_eq!(match_score(4, 1, 0, false, 1), 200);
        assert_eq!(match_score(3, 3, 0, false, 1), 300);
        assert_eq!(match_score(5, 2, 0, true, 3), 2400);
        assert!((sand_delta(4, 2, 1, 1) - 0.55).abs() < 1e-5);
        assert_eq!(combo_message(5, 5), Some(0));
        assert_eq!(combo_message(7, 20), Some(3));
        assert_eq!(combo_message(7, 4), None);
        let l = LvlDef::default();
        let s = Spec::new(41, true, 4, &l);
        assert_eq!((s.gems_required, s.max_gems, s.colors.len()), (205, 8, 7));
        assert_eq!(Spec::new(3, false, 0, &l).colors.len(), 5);
        assert_eq!(Spec::new(13, false, 0, &l).steel, (0., 0));
        assert_eq!(Spec::new(6, false, 0, &l).lock.1, 1);
    }

    #[test]
    fn bonus_areas() {
        let n: Vec<usize> = [1.1, 1.5, 2.1, 2.4].iter().map(|r| Board::tnt_cells((3, 3), *r).len()).collect();
        assert_eq!(n, [5, 9, 13, 21]);
        let mut rng = Rng(7);
        let mut b = board(CALM);
        for (lvl, want) in [(0u8, 4usize), (1, 8), (2, 11), (3, 15)] {
            b.at_mut((3, 3)).unwrap().att = Att::Bonus(FLASH, lvl);
            assert_eq!(b.blast(&[], &[((3, 3), 0.)], &mut rng).kills.len(), want);
        }
        // солидарность: 16 фишек цвета; 2 стали
        b.at_mut((0, 1)).unwrap().kind = STEEL;
        b.at_mut((1, 1)).unwrap().kind = STEEL;
        let same = b.find(|t| t.kind == 3).len();
        assert_eq!(b.at((3, 0)).unwrap().kind, 3);
        for lvl in 0..3u8 {
            b.at_mut((3, 0)).unwrap().att = Att::Bonus(SOLID, lvl);
            let mut t = b.clone();
            t.at_mut((3, 3)).unwrap().att = Att::None;
            let k = t.blast(&[(3, 0)], &[], &mut rng).kills.len();
            match lvl {
                0 => assert!(k >= same * 2 / 3 && k < same),
                1 => assert_eq!(k, same),
                _ => assert_eq!(k, same + 2),
            }
        }
    }

    #[test]
    fn chain_reaction_and_locks() {
        let mut b = board(CALM);
        b.at_mut((0, 0)).unwrap().att = Att::Bonus(TNT, 0);
        b.at_mut((1, 0)).unwrap().att = Att::Bonus(FLASH, 3);
        b.at_mut((1, 7)).unwrap().lock = 2;
        let r = b.blast(&[(0, 0)], &[], &mut Rng(3));
        assert_eq!(r.bonuses.len(), 2);
        assert!(r.kills.iter().any(|k| k.0 == (1, 7)), "луч уничтожает запертую фишку");
        let r = b.blast(&[(1, 7), (2, 7)], &[], &mut Rng(3));
        assert_eq!((r.unlocked, r.kills.len()), (vec![(1, 7)], 1));
    }

    #[test]
    fn collapse_fills_everything_around_locks() {
        let mut b = board(CALM);
        b.at_mut((0, 4)).unwrap().lock = 1;
        for y in [3, 5, 6, 7] {
            b.c[y][0] = None;
        }
        let fresh = b.collapse(|_| Tok::new(6));
        assert_eq!(fresh.len(), 4);
        assert!(Board::cells().all(|p| b.at(p).is_some()));
        assert_eq!(b.at((0, 4)).unwrap().lock, 1);
        let mut n = 0;
        while !b.settle(1. / 60.).0 {
            n += 1;
            assert!(n < 300);
        }
        assert!(Board::cells().all(|p| b.at(p).unwrap().y == 0.));
    }

    #[test]
    fn shuffle_always_playable() {
        let mut r = Rng(42);
        for lvl in 1..=41 {
            for hard in [false, true] {
                let l = LvlDef::default();
                let s = Spec::new(lvl, hard, 2, &l);
                let mut b = Board::generate(&s, &l, &[0; 6], &mut r);
                assert!(b.matches().is_empty() && !b.moves().is_empty());
                b.shuffle(&mut r);
                assert!(b.matches().is_empty() && !b.moves().is_empty());
            }
        }
    }

    #[test]
    fn shipped_levels_generate() {
        let mut r = Rng(5);
        for n in [1, 2, 7, 9, 10, 11, 22, 30] {
            let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/Data/Lvl/l{n}.lvl"));
            let l = crate::parse::parse_lvl(&crate::parse::read_text(&p));
            let s = Spec::new(n, false, 0, &l);
            for _ in 0..20 {
                let b = Board::generate(&s, &l, &[0; 6], &mut r);
                assert!(!b.moves().is_empty(), "уровень {n}");
                if n == 11 {
                    assert_eq!(b.at((0, 7)).unwrap().att, Att::Bonus(ADVISER, 0));
                }
                if n == 22 {
                    assert_eq!(b.at((3, 3)).unwrap().lock, 2);
                    assert_eq!(b.at((3, 3)).unwrap().att, Att::Gem);
                }
            }
        }
    }
}
