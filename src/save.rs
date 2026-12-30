//! Кампания, профили, сохранения, рекорды и трофеи.

use crate::board::Board;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const EPISODES: [(&str, u32); 5] = [("Museum", 5), ("Jungle", 6), ("Valley", 8), ("Door", 10), ("Treasury", 12)];
pub const LAST_LEVEL: u32 = 41;

/// Номер уровня 1..41 → (эпизод 1..5, уровень в эпизоде 1..).
pub fn episode_of(level: u32) -> (u32, u32) {
    let mut l = level.clamp(1, LAST_LEVEL);
    for (i, (_, n)) in EPISODES.iter().enumerate() {
        if l <= *n {
            return (i as u32 + 1, l);
        }
        l -= n;
    }
    (5, 12)
}
pub fn episode_start(ep: u32) -> u32 {
    1 + EPISODES.iter().take(ep as usize - 1).map(|e| e.1).sum::<u32>()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mini {
    Memory,
    Arcade,
    Thimbles,
    Blinker,
}
/// Бонус-уровень после уровня: (номер 1..8, игра, тир 1..2).
pub fn bonus_after(level: u32) -> Option<(u32, Mini, u32)> {
    use Mini::*;
    const T: [(u32, Mini, u32); 8] = [
        (5, Arcade, 1),
        (11, Memory, 1),
        (15, Blinker, 1),
        (19, Thimbles, 1),
        (24, Arcade, 2),
        (29, Memory, 2),
        (33, Blinker, 2),
        (37, Thimbles, 2),
    ];
    T.iter().position(|t| t.0 == level).map(|i| (i as u32 + 1, T[i].1, T[i].2))
}

pub const ITEMS: [&str; 16] = [
    "Violet", "White", "Blue", "Yellow", "Orange", "Red", "Timer", "Sandbox", "Gem", "Green", "TNT", "Score", "Flash",
    "Time", "Solidarity", "Adviser",
];
pub const UNLOCK: [&[u32]; 16] = [
    &[9, 17, 27, 39],
    &[11, 19, 26, 36],
    &[21, 29, 37],
    &[7, 18, 23, 31],
    &[6, 14, 28, 35],
    &[4, 15, 24, 32],
    &[3, 16, 26, 38],
    &[5, 15, 25, 37],
    &[2, 11, 20, 32],
    &[10, 19, 30, 39],
    &[2, 13, 28],
    &[8, 17, 30],
    &[7, 22, 34],
    &[5, 9, 21],
    &[3, 18, 29],
    &[12, 23, 33],
];
pub const IT_TIMER: usize = 6;
pub const IT_SAND: usize = 7;
pub const IT_GEM: usize = 8;
/// Предмет магазина для тотема цвета 0..6.
pub const TOTEM_ITEM: [usize; 7] = [9, 3, 5, 2, 4, 1, 0];
/// Предмет магазина для бонуса 0..5.
pub const BONUS_ITEM: [usize; 6] = [10, 13, 12, 15, 11, 14];

/// Сколько ступеней предмета открыто на уровне.
pub fn tiers_open(item: usize, level: u32) -> u8 {
    UNLOCK[item].iter().filter(|u| level >= **u).count() as u8
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub board: Board,
    pub time_left: f32,
    pub elapsed: f32,
    pub gems: u32,
    pub sand: f32,
    pub frenzy: f32,
    pub dust: f32,
    pub stars: u32,
    pub totem: Option<u8>,
    pub streak: u8,
    pub shuffles: u8,
    pub hint_used: bool,
    pub adviser: f32,
    pub steel_off: bool,
    pub score: i64,
    pub max_combo: u32,
    pub killed: u32,
    pub totems: u32,
    pub bonuses: u32,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default, Debug)]
pub enum Stage {
    #[default]
    Map,
    Shop,
    Level,
    Bonus,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Quest {
    pub hard: bool,
    pub level: u32,
    pub stage: Stage,
    pub lives: i32,
    pub score: i64,
    pub stars: u32,
    pub upgrades: [u8; 16],
    pub no_loss: u32,
    pub no_hint: u32,
    pub frenzies: u32,
    pub max_combo: u32,
    pub bonus_won: u32,
    pub killed: u32,
    pub totems_used: u32,
    pub bonuses_used: u32,
    /// Счёт, уже занесённый в рекорды по ходу этой игры.
    pub recorded: i64,
    /// Сколько раз подряд не хватило времени: каждая неудача чуть удлиняет следующий уровень.
    pub ease: u32,
    pub active: Option<Box<Snapshot>>,
}
impl Default for Quest {
    fn default() -> Self {
        Quest {
            hard: false,
            level: 1,
            stage: Stage::Map,
            lives: 3,
            score: 0,
            stars: 0,
            upgrades: [0; 16],
            no_loss: 0,
            no_hint: 0,
            frenzies: 0,
            max_combo: 0,
            bonus_won: 0,
            killed: 0,
            totems_used: 0,
            bonuses_used: 0,
            recorded: 0,
            ease: 0,
            active: None,
        }
    }
}
impl Quest {
    pub fn totem(&self, color: u8) -> u8 {
        self.upgrades[TOTEM_ITEM[color as usize]]
    }
    pub fn bonus_levels(&self) -> [u8; 6] {
        BONUS_ITEM.map(|i| self.upgrades[i])
    }
    /// Добавляет очки; возвращает число новых жизней (каждые 200 000).
    pub fn add_score(&mut self, n: i64) -> i32 {
        let before = self.score / 200_000;
        self.score += n;
        let up = (self.score / 200_000 - before) as i32;
        self.lives += up;
        up
    }
    pub fn buy(&mut self, i: usize) -> bool {
        if self.stars > 0 && self.upgrades[i] < tiers_open(i, self.level) {
            self.stars -= 1;
            self.upgrades[i] += 1;
            return true;
        }
        false
    }
    pub fn sell(&mut self, i: usize) -> bool {
        if self.upgrades[i] > 0 {
            self.stars += 1;
            self.upgrades[i] -= 1;
            return true;
        }
        false
    }
    pub fn can_spend(&self) -> bool {
        self.stars > 0 && (0..16).any(|i| self.upgrades[i] < tiers_open(i, self.level))
    }
}
pub fn min_lives(level: u32) -> i32 {
    if (6..31).contains(&level) { 4 } else { 3 }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub veteran: bool,
    pub tutorial: bool,
    pub seen: [bool; 16],
}
impl Default for Settings {
    fn default() -> Self {
        Settings { veteran: false, tutorial: true, seen: [false; 16] }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub profile: String,
    pub sound: f32,
    pub music: f32,
    pub fullscreen: bool,
    pub hq: bool,
    pub wide: bool,
    pub gamma: f32,
}
impl Default for Options {
    fn default() -> Self {
        Options { profile: String::new(), sound: 0.75, music: 1., fullscreen: true, hq: true, wide: true, gamma: 0.5 }
    }
}

/// Рекорды уровня: (очки, имя), (время, имя).
pub type LevelBest = HashMap<u32, ((i64, String), (f32, String))>;

pub struct Store {
    pub dir: PathBuf,
    pub opt: Options,
    pub settings: Settings,
    pub trophies: [u8; 9],
    pub scores: Vec<(String, i64)>,
    pub best: LevelBest,
}

fn load<T: DeserializeOwned>(p: &Path) -> Option<T> {
    // если основной файл повреждён (например, выключили свет), берём запасной
    let one = |p: &Path| serde_json::from_slice(&std::fs::read(p).ok()?).ok();
    one(p).or_else(|| one(&p.with_extension("bak")))
}
fn store<T: Serialize>(p: &Path, v: &T) {
    let res = (|| {
        std::fs::create_dir_all(p.parent().unwrap())?;
        let tmp = p.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(v)?)?;
        if load::<serde_json::Value>(p).is_some() {
            let _ = std::fs::rename(p, p.with_extension("bak"));
        }
        std::fs::rename(&tmp, p)
    })();
    if let Err(e) = res {
        eprintln!("не удалось сохранить {}: {e}", p.display());
    }
}

pub fn valid_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ('А'..='я').contains(&ch) || matches!(ch, 'Ё' | 'ё' | ' ' | '_')
}

impl Store {
    /// Папка сохранений: рядом с игрой, а если туда нельзя писать — в профиле пользователя.
    pub fn pick_dir(root: &Path) -> PathBuf {
        if let Ok(d) = std::env::var("MONT_SAVE_DIR") {
            return d.into();
        }
        let near = root.join("Data/Players");
        let probe = near.join(".probe");
        if std::fs::create_dir_all(&near).is_ok() && std::fs::write(&probe, b"x").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return near;
        }
        std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| ".".into()).join("Montesuma")
    }
    pub fn open(dir: PathBuf, names: &[String]) -> Store {
        let opt: Options = load(&dir.join("options.json")).unwrap_or_default();
        let scores = load(&dir.join("highscores.json")).unwrap_or_else(|| default_scores(names));
        let best = load(&dir.join("levels.json")).unwrap_or_default();
        let mut s = Store { dir, opt, settings: Settings::default(), trophies: [0; 9], scores, best };
        if !s.profiles().contains(&s.opt.profile) {
            s.opt.profile = s.profiles().first().cloned().unwrap_or_default();
        }
        s.load_profile();
        s
    }
    fn pdir(&self) -> PathBuf {
        self.dir.join(&self.opt.profile)
    }
    pub fn profiles(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().join("settings.json").exists() || e.path().join("settings.bak").exists())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        v.sort_by_key(|s| s.to_lowercase());
        v
    }
    pub fn load_profile(&mut self) {
        let ok = !self.opt.profile.is_empty();
        let d = self.pdir();
        self.settings = if ok { load(&d.join("settings.json")).unwrap_or_default() } else { Default::default() };
        self.trophies = if ok { load(&d.join("trophies.json")).unwrap_or_default() } else { [0; 9] };
    }
    pub fn select(&mut self, name: &str) {
        self.opt.profile = name.to_string();
        self.load_profile();
        self.save_options();
    }
    pub fn create(&mut self, name: &str) {
        self.opt.profile = name.to_string();
        self.settings = Settings::default();
        self.trophies = [0; 9];
        self.save_profile();
        self.save_options();
    }
    /// Удаляет профиль — только файлы, которые создала сама игра.
    pub fn delete(&mut self, name: &str) {
        if name.is_empty() || !name.chars().all(valid_char) {
            return;
        }
        let d = self.dir.join(name);
        for f in ["settings", "trophies", "quest", "quest_ep"] {
            for e in ["json", "bak", "tmp"] {
                let _ = std::fs::remove_file(d.join(format!("{f}.{e}")));
            }
        }
        let _ = std::fs::remove_dir(&d);
        if self.opt.profile == name {
            let next = self.profiles().first().cloned().unwrap_or_default();
            self.select(&next);
        }
    }
    pub fn save_options(&self) {
        store(&self.dir.join("options.json"), &self.opt);
    }
    pub fn save_profile(&self) {
        if !self.opt.profile.is_empty() {
            store(&self.pdir().join("settings.json"), &self.settings);
            store(&self.pdir().join("trophies.json"), &self.trophies);
        }
    }
    pub fn load_quest(&self) -> Option<Quest> {
        if self.opt.profile.is_empty() { None } else { load(&self.pdir().join("quest.json")) }
    }
    pub fn save_quest(&self, q: &Quest) {
        store(&self.pdir().join("quest.json"), q);
    }
    pub fn delete_quest(&self) {
        for e in ["json", "bak"] {
            let _ = std::fs::remove_file(self.pdir().join(format!("quest.{e}")));
        }
    }
    /// Автосохранение начала эпизода.
    pub fn save_episode(&self, q: &Quest) {
        store(&self.pdir().join("quest_ep.json"), q);
    }
    pub fn load_episode(&self) -> Option<Quest> {
        load(&self.pdir().join("quest_ep.json"))
    }
    /// Заносит результат в таблицу; возвращает место 1..10.
    pub fn add_score(&mut self, score: i64) -> Option<usize> {
        let i = self.scores.iter().position(|s| score > s.1)?;
        self.scores.insert(i, (self.opt.profile.clone(), score));
        self.scores.truncate(10);
        store(&self.dir.join("highscores.json"), &self.scores);
        Some(i + 1)
    }
    /// Обновляет запись текущей кампании: старый результат заменяется новым.
    pub fn update_score(&mut self, old: i64, new: i64) -> Option<usize> {
        let me = self.opt.profile.clone();
        if old > 0 {
            self.scores.retain(|s| !(s.0 == me && s.1 == old));
        }
        let r = self.add_score(new);
        if self.scores.len() < 10 && r.is_none() {
            self.scores.push((me, new));
            store(&self.dir.join("highscores.json"), &self.scores);
            return Some(self.scores.len());
        }
        r
    }
    pub fn level_best(&mut self, level: u32, score: i64, time: f32) -> ((i64, String), (f32, String)) {
        let me = self.opt.profile.clone();
        let e = self.best.entry(level).or_insert_with(|| ((score, me.clone()), (time, me.clone())));
        if score > e.0.0 {
            e.0 = (score, me.clone());
        }
        if time < e.1.0 {
            e.1 = (time, me);
        }
        let r = e.clone();
        store(&self.dir.join("levels.json"), &self.best);
        r
    }
    /// Поднимает трофеи до достигнутых ступеней; возвращает номера новых записей `Trophies.txt`.
    pub fn award(&mut self, reached: [u8; 9]) -> Vec<usize> {
        let mut out = vec![];
        for (cat, &r) in reached.iter().enumerate() {
            if r > self.trophies[cat] {
                self.trophies[cat] = r;
                out.push(trophy_index(cat, r));
            }
        }
        if !out.is_empty() {
            self.save_profile();
        }
        out
    }
}

pub fn default_scores(names: &[String]) -> Vec<(String, i64)> {
    const S: [i64; 10] = [420000, 375555, 331111, 286666, 242222, 197777, 153333, 108888, 55000, 50000];
    S.iter().enumerate().map(|(i, s)| (names.get(i).cloned().unwrap_or_default(), *s)).collect()
}

pub fn trophy_index(cat: usize, tier: u8) -> usize {
    let t = tier.max(1) as usize - 1;
    match cat {
        0 => t,
        1..=6 => 2 + (cat - 1) * 3 + t,
        7 => 20,
        _ => 21 + t,
    }
}

/// Достигнутые ступени по итогам уровня. `time_left` — остаток времени при победе.
pub fn reached(q: &Quest, time_left: Option<f32>, place: Option<usize>, finished: bool) -> [u8; 9] {
    let tier = |v: i64, t: [i64; 3]| t.iter().filter(|x| v >= **x).count() as u8;
    [
        if finished { 1 + q.hard as u8 } else { 0 },
        tier(q.no_loss as i64, [10, 15, 20]),
        tier(q.max_combo as i64, [6, 10, 15]),
        tier(q.score, [500_000, 1_000_000, 2_500_000]),
        place.map_or(0, |p| 4u8.saturating_sub(p as u8)),
        tier(q.no_hint as i64, [10, 20, 30]),
        tier(q.frenzies as i64, [50, 100, 200]),
        (q.bonus_won >= 8) as u8,
        time_left.map_or(0, |t| [10., 5., 2.].iter().filter(|x| t <= **x).count() as u8),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episodes() {
        assert_eq!(episode_of(1), (1, 1));
        assert_eq!(episode_of(5), (1, 5));
        assert_eq!(episode_of(6), (2, 1));
        assert_eq!(episode_of(22), (4, 3));
        assert_eq!(episode_of(30), (5, 1));
        assert_eq!(episode_of(41), (5, 12));
        assert_eq!([1, 2, 3, 4, 5].map(episode_start), [1, 6, 12, 20, 30]);
        assert_eq!(bonus_after(33), Some((7, Mini::Blinker, 2)));
        assert_eq!(bonus_after(6), None);
    }

    #[test]
    fn shop_and_lives() {
        let mut q = Quest { level: 4, stars: 2, ..Default::default() };
        assert!(q.can_spend() && q.buy(5) && !q.buy(5));
        assert_eq!((q.totem(2), q.stars), (1, 1));
        assert!(!q.buy(0) && q.sell(5) && !q.sell(5));
        assert_eq!(q.stars, 2);
        q.score = 199_950;
        assert_eq!((q.add_score(100), q.lives), (1, 4));
        assert_eq!(q.bonus_levels(), [0; 6]);
    }

    #[test]
    fn trophies() {
        let mut idx = vec![];
        for (cat, n) in [2, 3, 3, 3, 3, 3, 3, 1, 3].iter().enumerate() {
            idx.extend((1..=*n).map(|t| trophy_index(cat, t)));
        }
        assert_eq!(idx, (0..24).collect::<Vec<_>>());
        let q = Quest { no_loss: 15, max_combo: 6, score: 2_500_000, bonus_won: 8, hard: true, ..Default::default() };
        assert_eq!(reached(&q, Some(4.9), Some(1), true), [2, 2, 1, 3, 3, 0, 0, 1, 2]);
        assert_eq!(reached(&Quest::default(), None, Some(9), false), [0; 9]);
    }

    #[test]
    fn store_roundtrip_and_recovery() {
        let d = std::env::temp_dir().join(format!("mont_test_{}", std::process::id()));
        let mut s = Store::open(d.clone(), &[]);
        assert!(s.profiles().is_empty() && s.load_quest().is_none());
        s.create("Мама");
        let mut q = Quest { level: 7, ..Default::default() };
        s.save_quest(&q);
        q.level = 8;
        s.save_quest(&q);
        assert_eq!(s.load_quest().unwrap().level, 8);
        // повреждённый файл — берётся предыдущее сохранение
        std::fs::write(d.join("Мама/quest.json"), b"{oops").unwrap();
        assert_eq!(s.load_quest().unwrap().level, 7);
        assert_eq!(s.add_score(400_000), Some(2));
        assert_eq!(s.add_score(10), None);
        assert_eq!(s.award([1, 0, 0, 0, 2, 0, 0, 0, 0]), [0, 12]);
        assert!(s.award([1, 0, 0, 0, 1, 0, 0, 0, 0]).is_empty());
        let s2 = Store::open(d.clone(), &[]);
        assert_eq!((s2.opt.profile.as_str(), s2.trophies[4]), ("Мама", 2));
        s.delete("Мама");
        assert!(s.profiles().is_empty());
        let _ = std::fs::remove_dir_all(d);
    }
}
