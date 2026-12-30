//! Разбор текстовых и бинарных форматов из `assets/Data` (все тексты — CP1251).

use std::collections::HashMap;
use std::path::Path;

pub fn read_text(path: &Path) -> String {
    match std::fs::read(path) {
        Ok(b) => encoding_rs::WINDOWS_1251.decode(&b).0.into_owned(),
        Err(e) => {
            eprintln!("нет файла {}: {e}", path.display());
            String::new()
        }
    }
}

// ---------------------------------------------------------------- .cfg / .ini

/// INI-подобный конфиг: `[Секция]`, `Ключ=значения через пробел`, `;` — комментарий.
#[derive(Default, Clone)]
pub struct Cfg(HashMap<String, HashMap<String, String>>);

impl Cfg {
    pub fn parse(text: &str) -> Cfg {
        let mut out = Cfg::default();
        let mut sec = String::new();
        for line in text.lines() {
            let line = line.split(';').next().unwrap_or("").trim();
            if let Some(name) = line.strip_prefix('[') {
                sec = name.trim_end_matches(']').to_lowercase();
            } else if let Some((k, v)) = line.split_once('=') {
                let v = v.trim().trim_matches('"').to_string();
                out.0.entry(sec.clone()).or_default().insert(k.trim().to_lowercase(), v);
            }
        }
        out
    }
    pub fn get(&self, sec: &str, key: &str) -> Option<&str> {
        self.0.get(&sec.to_lowercase())?.get(&key.to_lowercase()).map(|s| s.as_str())
    }
    pub fn vec(&self, sec: &str, key: &str) -> Vec<f32> {
        self.get(sec, key)
            .map(|s| s.split_whitespace().filter_map(|x| x.parse().ok()).collect())
            .unwrap_or_default()
    }
    pub fn f(&self, sec: &str, key: &str, def: f32) -> f32 {
        self.vec(sec, key).first().copied().unwrap_or(def)
    }
    /// Ровно `N` чисел или `None`, если ключа нет / чисел меньше.
    pub fn arr<const N: usize>(&self, sec: &str, key: &str) -> Option<[f32; N]> {
        let v = self.vec(sec, key);
        if v.len() < N { None } else { v[..N].try_into().ok() }
    }
    /// Цвет `R G B [A]` в диапазоне 0..1.
    pub fn color(&self, sec: &str, key: &str) -> Option<[f32; 4]> {
        let v = self.vec(sec, key);
        if v.len() < 3 {
            return None;
        }
        Some([v[0] / 255., v[1] / 255., v[2] / 255., v.get(3).copied().unwrap_or(255.) / 255.])
    }
}

// ---------------------------------------------------------------- .vsf

#[derive(Clone, Debug, PartialEq)]
enum Tk {
    Word(String),
    Str(String),
    Sym(char),
}

fn tokenize(text: &str) -> Vec<Tk> {
    let mut out = vec![];
    let mut it = text.chars().peekable();
    while let Some(&ch) = it.peek() {
        match ch {
            '#' => {
                while it.peek().is_some_and(|c| *c != '\n') {
                    it.next();
                }
            }
            '"' => {
                it.next();
                let mut s = String::new();
                for c in it.by_ref() {
                    if c == '"' {
                        break;
                    }
                    s.push(c);
                }
                out.push(Tk::Str(s.replace("\\n", "\n")));
            }
            '{' | '}' | '(' | ')' => {
                out.push(Tk::Sym(ch));
                it.next();
            }
            c if c.is_whitespace() || c == ',' => {
                it.next();
            }
            _ => {
                let mut s = String::new();
                while let Some(&c) = it.peek() {
                    if c.is_whitespace() || "{}(),\"#".contains(c) {
                        break;
                    }
                    s.push(c);
                    it.next();
                }
                out.push(Tk::Word(s));
            }
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind {
    #[default]
    Static,
    Button,
    Checkbox,
    Scroller,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Width,
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Eq, PartialOrd, Ord)]
pub enum Blend {
    #[default]
    Alpha,
    Add,
    Mul,
    Screen,
    MaskA,
    MaskB,
    MaskAdd,
    MaskMul,
}

pub fn blend_of(s: &str) -> Blend {
    match s.to_lowercase().as_str() {
        "add" => Blend::Add,
        "mul" => Blend::Mul,
        "screen" => Blend::Screen,
        _ => Blend::Alpha,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Elem {
    pub kind: Kind,
    pub id: i32,
    pub group: i32,
    pub pos: [f32; 3],
    pub size: [f32; 2],
    pub z: Option<f32>,
    pub pic: [f32; 2],
    pub pic_size: Option<[f32; 2]>,
    pub tex: Option<String>,
    pub tex_size: Option<[f32; 2]>,
    pub states: HashMap<String, [f32; 8]>,
    pub blend: Blend,
    pub color: Option<[f32; 4]>,
    pub text: Option<String>,
    pub text_color: Option<[f32; 4]>,
    pub text_states: HashMap<String, [f32; 4]>,
    pub font: usize,
    pub char_size: Option<[f32; 2]>,
    pub align: Align,
    pub interval: Option<f32>,
    pub note: [f32; 2],
    pub note_w: Option<f32>,
    pub scroller: [f32; 2],
    // состояние во время работы
    pub hidden: bool,
    pub disabled: bool,
    pub checked: bool,
    pub value: f32,
}

#[derive(Clone, Debug, Default)]
pub struct FormDef {
    pub pos: [f32; 3],
    pub size: [f32; 2],
    pub tiling: Option<[String; 3]>,
    pub elems: Vec<Elem>,
}

pub fn hex_color(s: &str) -> [f32; 4] {
    let v = u32::from_str_radix(s, 16).unwrap_or(0xFFFFFFFF);
    let v = if s.len() <= 6 { v | 0xFF000000 } else { v };
    let b = |sh: u32| ((v >> sh) & 255) as f32 / 255.;
    [b(16), b(8), b(0), b(24)]
}

struct P {
    t: Vec<Tk>,
    i: usize,
}

impl P {
    fn peek(&self) -> Option<&Tk> {
        self.t.get(self.i)
    }
    fn next(&mut self) -> Option<Tk> {
        self.i += 1;
        self.t.get(self.i - 1).cloned()
    }
    fn word(&mut self) -> String {
        match self.next() {
            Some(Tk::Word(s)) | Some(Tk::Str(s)) => s,
            _ => String::new(),
        }
    }
    fn nums<const N: usize>(&mut self) -> [f32; N] {
        let mut o = [0.; N];
        for v in o.iter_mut() {
            if let Some(Tk::Word(w)) = self.peek() {
                if let Ok(x) = w.parse() {
                    *v = x;
                    self.i += 1;
                }
            }
        }
        o
    }
    fn color(&mut self) -> [f32; 4] {
        if self.peek() == Some(&Tk::Sym('(')) {
            self.i += 1;
            let mut v = vec![];
            while let Some(t) = self.next() {
                match t {
                    Tk::Sym(')') => break,
                    Tk::Word(w) => v.push(w.parse::<f32>().unwrap_or(255.) / 255.),
                    _ => {}
                }
            }
            v.resize(4, 1.);
            [v[0], v[1], v[2], v[3]]
        } else {
            hex_color(&self.word())
        }
    }
}

pub fn parse_vsf(text: &str) -> FormDef {
    let mut p = P { t: tokenize(text), i: 0 };
    let mut form = FormDef::default();
    let mut defs: HashMap<String, i32> = HashMap::new();
    while let Some(t) = p.next() {
        let Tk::Word(w) = t else { continue };
        match w.to_lowercase().as_str() {
            "define" => {
                let n = p.word();
                let v = p.word().parse().unwrap_or(0);
                defs.insert(n, v);
            }
            "position" => form.pos = p.nums(),
            "size" => form.size = p.nums(),
            "screenwidth" => {
                p.nums::<1>();
            }
            "color" => {
                p.color();
            }
            "tiling" => {
                let mut tl = [String::new(), String::new(), String::new()];
                p.next();
                while let Some(t) = p.next() {
                    match t {
                        Tk::Sym('}') => break,
                        Tk::Word(w) => match w.to_lowercase().as_str() {
                            "corners" => tl[0] = p.word(),
                            "sides" => tl[1] = p.word(),
                            "background" => tl[2] = p.word(),
                            _ => {}
                        },
                        _ => {}
                    }
                }
                form.tiling = Some(tl);
            }
            "element" => {
                let mut e = Elem { id: -1, group: -1, ..Default::default() };
                e.kind = match p.word().to_lowercase().as_str() {
                    "button" => Kind::Button,
                    "checkbox" => Kind::Checkbox,
                    "scroller" => Kind::Scroller,
                    _ => Kind::Static,
                };
                while let Some(t) = p.next() {
                    match t {
                        Tk::Sym('{') => break,
                        Tk::Word(w) if w.eq_ignore_ascii_case("id") => {
                            let n = p.word();
                            e.id = n.parse().ok().or(defs.get(&n).copied()).unwrap_or(-1);
                        }
                        _ => {}
                    }
                }
                parse_elem(&mut p, &mut e);
                form.elems.push(e);
            }
            _ => {}
        }
    }
    form
}

fn parse_elem(p: &mut P, e: &mut Elem) {
    while let Some(t) = p.next() {
        let w = match t {
            Tk::Sym('}') => return,
            Tk::Word(w) => w,
            _ => continue,
        };
        match w.to_lowercase().as_str() {
            "position" => e.pos = p.nums(),
            "size" => e.size = p.nums(),
            "picture" => {
                let v = p.nums::<3>();
                e.pic = [v[0], v[1]];
            }
            "picturesize" => e.pic_size = Some(p.nums()),
            "texture" => e.tex = Some(p.word()),
            "texturesize" => e.tex_size = Some(p.nums()),
            "state" => {
                let n = p.word().to_lowercase();
                e.states.insert(n, p.nums());
            }
            "filter" => e.blend = blend_of(&p.word()),
            "color" => e.color = Some(p.color()),
            "text" => {
                let s = p.word();
                e.text = Some(match e.text.take() {
                    Some(o) => format!("{o}\n{s}"),
                    None => s,
                });
            }
            "textcolor" => e.text_color = Some(p.color()),
            "textstate" => {
                let n = p.word().to_lowercase();
                e.text_states.insert(n, p.color());
            }
            "font" => e.font = p.nums::<1>()[0] as usize,
            "charsize" => e.char_size = Some(p.nums()),
            "alignment" => {
                e.align = match p.word().to_lowercase().as_str() {
                    "center" => Align::Center,
                    "right" => Align::Right,
                    "width" => Align::Width,
                    _ => Align::Left,
                }
            }
            "interval" => e.interval = Some(p.nums::<1>()[0]),
            "noteshift" => {
                let v = p.nums::<3>();
                e.note = [v[0], v[1]];
            }
            "specialnotewidth" => e.note_w = Some(p.nums::<1>()[0]),
            "scrollersize" => e.scroller = p.nums(),
            "zorder" => e.z = Some(p.nums::<1>()[0]),
            "interrupt" => e.group = p.nums::<1>()[0] as i32,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- .vfd

#[derive(Clone, Copy, Default)]
pub struct Glyph {
    pub w: f32,
    pub h: f32,
    pub bx: f32,
    pub adv: f32,
    pub uv: [f32; 4],
    pub oy: f32,
}

#[derive(Clone)]
pub struct FontDef {
    pub ch: f32,
    pub space: f32,
    pub line: f32,
    pub glyphs: Vec<Glyph>,
}

pub fn parse_vfd(b: &[u8]) -> Option<FontDef> {
    if b.len() < 24 + 256 * 48 {
        return None;
    }
    let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let i = |o: usize| i32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let glyphs = (0..256)
        .map(|k| {
            let o = 24 + k * 48;
            Glyph {
                w: f(o),
                h: f(o + 4),
                bx: f(o + 8),
                adv: f(o + 0x18),
                uv: [f(o + 0x1c), f(o + 0x20), f(o + 0x24), f(o + 0x28)],
                oy: f(o + 0x2c),
            }
        })
        .collect();
    Some(FontDef { ch: i(12) as f32, space: f(16), line: f(20), glyphs })
}

// ---------------------------------------------------------------- .lvl

pub type Grid = [[u8; 8]; 8];

#[derive(Clone, Default, Debug)]
pub struct LvlDef {
    pub gems_count: Option<u32>,
    pub set: Option<Vec<u8>>,
    pub steel: Option<(f32, u32)>,
    pub lock: Option<(f32, u32)>,
    /// `a..g` — случайное соответствие, `A..G` — фиксированный цвет из `fixed_colors`.
    pub begin: Option<Grid>,
    pub fixed_colors: HashMap<u8, u8>,
    pub gems: Option<Grid>,
    pub locks: Option<Grid>,
    pub fixed: Option<Grid>,
    pub bonus: Option<Grid>,
    pub bonus_level: HashMap<u8, u8>,
}

pub fn parse_lvl(text: &str) -> LvlDef {
    let mut p = P { t: tokenize(text), i: 0 };
    let mut l = LvlDef::default();
    while let Some(t) = p.next() {
        let Tk::Word(w) = t else { continue };
        let key = w.to_lowercase();
        match key.as_str() {
            "gemscount" => l.gems_count = Some(p.nums::<1>()[0] as u32),
            "steel" | "lock" => {
                let v = p.nums::<2>();
                let v = Some((v[0], v[1] as u32));
                if key == "steel" { l.steel = v } else { l.lock = v }
            }
            "set" => {
                let mut s = vec![];
                while let Some(t) = p.next() {
                    match t {
                        Tk::Sym('}') => break,
                        Tk::Word(w) => s.extend(w.parse::<u8>().ok()),
                        _ => {}
                    }
                }
                l.set = Some(s);
            }
            "begin" | "gems" | "locks" | "fixed" | "bonus" => {
                let mut g = [[b'-'; 8]; 8];
                let mut row = 0;
                while let Some(t) = p.next() {
                    match t {
                        Tk::Sym('}') => break,
                        Tk::Str(s) if row < 8 => {
                            for (c, ch) in s.bytes().take(8).enumerate() {
                                g[row][c] = ch;
                            }
                            row += 1;
                        }
                        Tk::Word(w) if w.eq_ignore_ascii_case("level") => {
                            let v = p.nums::<2>();
                            l.bonus_level.insert(v[0] as u8, v[1] as u8);
                        }
                        Tk::Word(w) if w.len() == 1 => {
                            let v = p.nums::<1>()[0] as u8;
                            l.fixed_colors.insert(w.as_bytes()[0], v);
                        }
                        _ => {}
                    }
                }
                match key.as_str() {
                    "begin" => l.begin = Some(g),
                    "gems" => l.gems = Some(g),
                    "locks" => l.locks = Some(g),
                    "fixed" => l.fixed = Some(g),
                    _ => l.bonus = Some(g),
                }
            }
            _ => {}
        }
    }
    l
}

// ---------------------------------------------------------------- тексты

pub fn parse_strings(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(q) = line.find('"') {
            let key = line[..q].trim();
            let val = line[q + 1..].trim_end().trim_end_matches('"');
            if !key.is_empty() {
                out.insert(key.to_string(), val.replace("\\n", "\n"));
            }
        }
    }
    out
}

/// Блоки, разделённые строками, начинающимися с `#`; первый блок — всё до первого `#`.
pub fn parse_blocks(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            out.push(String::new());
        } else {
            let last = out.last_mut().unwrap();
            if !last.is_empty() {
                last.push('\n');
            }
            last.push_str(line.trim());
        }
    }
    out.into_iter().map(|s| s.trim().to_string()).collect()
}

/// `# <Имя> <уровень> <кнопка>` → текст.
pub fn parse_shop(text: &str) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    let mut key = String::new();
    for line in text.lines() {
        if let Some(h) = line.trim().strip_prefix('#') {
            key = h.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        } else if !key.is_empty() && !line.trim().is_empty() {
            let e = out.entry(key.clone()).or_default();
            if !e.is_empty() {
                e.push('\n');
            }
            e.push_str(line.trim());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(p: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/Data").join(p)
    }

    #[test]
    fn all_forms_parse() {
        let mut n = 0;
        for f in std::fs::read_dir(data("Forms")).unwrap() {
            let f = f.unwrap().path();
            if f.extension().is_some_and(|e| e == "vsf") {
                let form = parse_vsf(&read_text(&f));
                assert!(!form.elems.is_empty(), "{f:?}");
                for e in &form.elems {
                    assert!(e.size[0] > 0. && e.size[1] > 0., "{f:?} {e:?}");
                }
                n += 1;
            }
        }
        assert_eq!(n, 25);
    }

    #[test]
    fn vsf_quirks() {
        let f = parse_vsf(
            "define X 5\nElement Checkbox ID X\n{\nTextColor(255,0,0,255)\nColor 40FF8000 State Normal 1 2 3 4 5 6 7 8\ntext \"a\"\nText \"b\"\nZorder -5\n}",
        );
        let e = &f.elems[0];
        assert_eq!((e.id, e.kind), (5, Kind::Checkbox));
        assert_eq!(e.text.as_deref(), Some("a\nb"));
        assert_eq!(e.states["normal"][7], 8.);
        assert_eq!(e.z, Some(-5.));
        let c = e.color.unwrap();
        assert!((c[3] - 64. / 255.).abs() < 1e-4 && c[0] == 1. && c[2] == 0.);
    }

    #[test]
    fn fonts_and_levels() {
        for (n, h) in [("Font", 21.), ("GemsDigitsFont", 20.), ("Big", 38.), ("Newspaper", 14.)] {
            let f = parse_vfd(&std::fs::read(data(&format!("Fonts/{n}.vfd"))).unwrap()).unwrap();
            assert_eq!(f.ch, h);
        }
        let l = parse_lvl(&read_text(&data("Lvl/l30.lvl")));
        let b = l.begin.unwrap();
        assert_eq!(b[3], *b"BBBBsssB");
        assert_eq!(l.fixed_colors[&b'A'], 1);
        assert_eq!(l.bonus_level[&0], 2);
        assert_eq!(l.bonus.unwrap()[4], *b"----0-0-");
        assert_eq!(parse_lvl(&read_text(&data("Lvl/l9.lvl"))).lock, Some((0., 0)));
        assert_eq!(parse_lvl(&read_text(&data("Lvl/l22.lvl"))).locks.unwrap()[3], *b"00022000");
    }

    #[test]
    fn texts() {
        let s = parse_strings(&read_text(&data("Txt/Strings.txt")));
        assert_eq!(s["IDS_COMBO1_STRING"], "ХОРОШЕЕ\nКОМБО");
        // дневник: по записи перед каждым уровнем со 2-го по 41-й
        assert_eq!(parse_blocks(&read_text(&data("Txt/Story.txt"))).iter().filter(|s| !s.is_empty()).count(), 40);
        let t: Vec<_> = parse_blocks(&read_text(&data("Txt/Trophies.txt")));
        assert_eq!(t.iter().filter(|s| !s.is_empty()).count(), 24);
        let shop = parse_shop(&read_text(&data("Txt/Shop.txt")));
        assert!(shop["violet 1"].contains("Тотем Подарков"));
        let c = Cfg::parse(&read_text(&data("Config/Background.cfg")));
        assert_eq!(c.arr::<4>("Museum", "Gem1"), Some([280., 474., 56., 56.]));
    }
}
