//! «Сокровища Монтесумы» — три в ряд. Точка входа, загрузка ресурсов и главный цикл.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod bg;
mod board;
mod ctx;
mod form;
mod game;
mod mini;
mod parse;
mod save;
mod shop;
mod vfx;

use app::App;
use ctx::*;
use macroquad::miniquad;
use macroquad::prelude::*;
use parse::Blend;
use save::Store;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

fn find_assets() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut dirs: Vec<PathBuf> = exe.ancestors().skip(1).take(4).map(|p| p.join("assets")).collect();
    dirs.extend(std::env::current_dir().map(|d| d.join("assets")));
    dirs.into_iter().find(|d| d.join("Data/Forms/MainMenu.vsf").exists())
}

fn arg(name: &str) -> Option<String> {
    let mut it = std::env::args().skip_while(|a| a != name);
    it.next()?;
    Some(it.next().unwrap_or_default())
}

fn icon(root: &Path) -> Option<miniquad::conf::Icon> {
    // красная фишка с кристаллом — как на заставке
    let img = image::open(root.join("Data/Gfx/Caps_d.png")).ok()?.crop_imm(160, 0, 78, 78);
    let at = |n: u32| img.resize_exact(n, n, image::imageops::FilterType::Lanczos3).to_rgba8().into_raw();
    Some(miniquad::conf::Icon { small: at(16).try_into().ok()?, medium: at(32).try_into().ok()?, big: at(64).try_into().ok()? })
}

fn conf() -> Conf {
    let root = find_assets();
    let dir = root.as_ref().map(|r| Store::pick_dir(r));
    let full = dir.is_none_or(|d| Store::open(d, &[]).opt.fullscreen);
    let test = arg("--shot").is_some() || arg("--auto").is_some();
    Conf {
        window_title: "Сокровища Монтесумы".into(),
        window_width: 1024,
        window_height: 768,
        high_dpi: true,
        fullscreen: full && !test,
        sample_count: 1,
        icon: root.and_then(|r| icon(&r)),
        platform: miniquad::conf::Platform { swap_interval: Some(if arg("--auto").is_some() { 0 } else { 1 }), ..Default::default() },
        ..Default::default()
    }
}

enum Loaded {
    Tex(String, u32, u32, Vec<u8>),
    Snd(Option<(String, kira::sound::static_sound::StaticSoundData)>),
}

fn load_image(p: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let mut img = image::open(p).map_err(|e| eprintln!("{}: {e}", p.display())).ok()?.to_rgba8();
    let stem = p.file_stem()?.to_str()?;
    let alpha = p.with_file_name(format!("{stem}_alpha.jpg"));
    if alpha.exists() {
        let a = image::open(&alpha).ok()?.to_luma8();
        for (x, y, px) in img.enumerate_pixels_mut() {
            px[3] = if x < a.width() && y < a.height() { a.get_pixel(x, y)[0] } else { 255 };
        }
    }
    if stem.eq_ignore_ascii_case("ValleyMask") {
        // в этом файле небо чёрное, а нам нужна маска неба
        for px in img.pixels_mut() {
            for i in 0..3 {
                px[i] = 255 - px[i];
            }
        }
    }
    Some((img.width(), img.height(), img.into_raw()))
}

fn spawn_loader(root: &Path) -> (usize, mpsc::Receiver<Loaded>) {
    let mut files: Vec<PathBuf> = vec![];
    for dir in ["Data/Gfx", "Data/Fonts", "Data/Sfx"] {
        for f in std::fs::read_dir(root.join(dir)).into_iter().flatten().flatten().map(|f| f.path()) {
            let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            let name = f.file_stem().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if ["png", "jpg", "tga", "bmp", "ogg"].contains(&ext.as_str()) && !name.ends_with("_alpha") && name != "loading" {
                files.push(f);
            }
        }
    }
    let (tx, rx) = mpsc::channel();
    let total = files.len();
    let (files, next) = (Arc::new(files), Arc::new(AtomicUsize::new(0)));
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).clamp(1, 6));
    for _ in 0..threads {
        let (tx, files, next) = (tx.clone(), files.clone(), next.clone());
        std::thread::spawn(move || {
            while let Some(f) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                let name = f.file_stem().unwrap().to_string_lossy().to_lowercase();
                let r = if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("ogg")) {
                    Loaded::Snd(audio::Audio::decode(f))
                } else {
                    let font = f.parent().is_some_and(|p| p.ends_with("Fonts"));
                    let name = if font { format!("font_{name}") } else { name };
                    let (w, h, px) = load_image(f).unwrap_or((1, 1, vec![0; 4]));
                    Loaded::Tex(name, w, h, px)
                };
                if tx.send(r).is_err() {
                    return;
                }
            }
        });
    }
    (total, rx)
}

fn draw_loading(c: &mut Ctx, k: f32) {
    c.img("loading", [0., 0., 1024., 768.], [0., 0., W, H], 10., Blend::Alpha, WHITE4);
    let w = 267. * k;
    c.img("loading", [0., 800., w, 851.], [378., 640., w, 51.], 5., Blend::Alpha, WHITE4);
}

fn read_input(c: &mut Ctx) {
    use KeyCode::*;
    c.inp = Input {
        m: Ctx::mouse_virtual(),
        pressed: is_mouse_button_pressed(MouseButton::Left),
        down: is_mouse_button_down(MouseButton::Left),
        released: is_mouse_button_released(MouseButton::Left),
        esc: is_key_pressed(Escape),
        enter: (is_key_pressed(Enter) || is_key_pressed(KpEnter)) && !is_key_down(LeftAlt) && !is_key_down(RightAlt),
        space: is_key_pressed(Space),
        back: is_key_pressed(Backspace),
        key: get_last_key_pressed().is_some(),
    };
    c.chars.clear();
    while let Some(ch) = get_char_pressed() {
        c.chars.push(ch);
    }
}

fn save_png(c: &Ctx, path: &str) {
    if let Some(rt) = &c.rt {
        let img = rt.texture.get_texture_data();
        let (w, h) = (img.width() as u32, img.height() as u32);
        let mut out = image::RgbaImage::from_raw(w, h, img.bytes).expect("кадр");
        image::imageops::flip_vertical_in_place(&mut out);
        out.pixels_mut().for_each(|p| p[3] = 255);
        if let Err(e) = out.save(path) {
            eprintln!("{path}: {e}");
        }
    }
}

/// `--shot экран,экран@сек,... папка` — снимки экранов; клики: `MONT_CLICKS=сек:x:y[:x2:y2],...` (вторая точка — перетаскивание).
async fn run_shots(c: &mut Ctx, app: &mut App, list: &str, out: &str) {
    let clicks: Vec<Vec<f32>> = std::env::var("MONT_CLICKS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.split(':').filter_map(|x| x.parse().ok()).collect::<Vec<f32>>())
        .filter(|v| v.len() == 3 || v.len() == 5)
        .collect();
    c.dt = 1. / 60.;
    for item in list.split(',') {
        let (name, sec) = item.split_once('@').unwrap_or((item, "2.5"));
        let (name, extra) = name.split_once('+').unwrap_or((name, ""));
        let sec: f32 = sec.parse().unwrap_or(2.5);
        app.debug_open(c, name);
        let (mut t, mut hold, mut ready) = (0., 0, 0.);
        c.inp = Input { m: vec2(700., 760.), ..Default::default() };
        let mut total = 0.;
        while t < sec || (!extra.is_empty() && ready == 0. && total < 10.) {
            total += c.dt;
            t += c.dt;
            c.time += c.dt;
            c.inp.pressed = false;
            c.inp.released = false;
            if hold > 0 {
                hold -= 1;
                if hold == 0 {
                    (c.inp.released, c.inp.down) = (true, false);
                }
            }
            for k in &clicks {
                if hold == 2 && k.len() == 5 && t - k[0] < 0.2 && t > k[0] {
                    c.inp.m = vec2(k[3], k[4]);
                }
                if t >= k[0] && t - c.dt < k[0] {
                    c.inp.m = vec2(k[1], k[2]);
                    (c.inp.pressed, c.inp.down, hold) = (true, true, 4);
                }
            }
            if let Some(g) = app.debug_game().filter(|_| !extra.is_empty()) {
                if ready == 0. && g.idle() {
                    ready = t.max(0.01);
                    let n = extra[extra.len() - 1..].parse::<u8>().unwrap_or(0);
                    match &extra[..1] {
                        "b" => g.debug_bonuses(n),
                        "x" => {
                            g.debug_bonuses(3);
                            g.debug_blast(n);
                        }
                        "t" => g.debug_totem(n, 3),
                        "f" => g.debug_frenzy(),
                        "l" => g.debug_time(0.01),
                        "w" => g.debug_win(),
                        "s" => g.s.adviser = 10.,
                        _ => {}
                    }
                    // время снимка отсчитывается от включения эффекта
                    t = 0.;
                }
            }
            app.update(c);
            c.audio.update(c.dt);
        }
        app.draw(c);
        c.draw_cursor();
        c.flush();
        c.present();
        next_frame().await;
        save_png(c, &format!("{out}/{}.png", item.replace(['@', '+'], "_")));
    }
}

/// `--auto с_уровня [секунд]` — сквозное прохождение кампании автопилотом в ускоренном времени.
async fn run_auto(c: &mut Ctx, app: &mut App, from: u32, limit: f64) {
    app.debug_campaign(c, from);
    let start = std::time::Instant::now();
    let (mut last, mut game_t) = (String::new(), 0f64);
    c.dt = 1. / 30.;
    c.hq = false;
    while start.elapsed().as_secs_f64() < limit && !(app.finished && app.debug_status().starts_with("меню")) {
        for _ in 0..3000 {
            app.update(c);
            game_t += c.dt as f64;
            let s = app.debug_status();
            if s != last {
                if s.split(':').next() != last.split(':').next() {
                    println!("[{game_t:8.0}] {s}");
                }
                last = s;
            }
        }
        app.draw(c);
        c.flush();
        c.present();
        next_frame().await;
    }
    println!("{} за {:.0} с: {}", if app.finished { "ПРОЙДЕНО" } else { "НЕ ЗАКОНЧЕНО" }, start.elapsed().as_secs_f64(), app.debug_status());
}

#[macroquad::main(conf)]
async fn main() {
    let Some(root) = find_assets() else {
        loop {
            clear_background(BLACK);
            draw_text("Folder 'assets' was not found next to the game.", 60., 100., 32., WHITE);
            draw_text("Please keep montesuma-rs.exe and 'assets' together.", 60., 140., 32., WHITE);
            next_frame().await;
        }
    };
    let (shot, auto) = (arg("--shot"), arg("--auto"));
    let test = shot.is_some() || auto.is_some();
    let seed = arg("--seed").and_then(|s| s.parse().ok()).unwrap_or(if test { 12345 } else { (miniquad::date::now() * 1000.) as u64 });
    gl_set_drawcall_buffer_capacity(20000, 30000);
    let mut c = Ctx::new(root.clone(), test, seed);
    c.init_gl();
    let names: Vec<String> = (1..=10).map(|i| c.s(&format!("HIGHNAME{i}"))).collect();
    let store = Store::open(Store::pick_dir(&root), &names);
    c.gamma = store.opt.gamma;
    c.wide = store.opt.wide;
    c.hq = store.opt.hq;
    show_mouse(false);
    prevent_quit();

    if let Some((w, h, px)) = load_image(&root.join("Data/Gfx/Loading.jpg")) {
        c.add_tex("loading", w, h, &px);
    }
    let (total, rx) = spawn_loader(&root);
    let mut done = 0;
    while done < total {
        let t0 = get_time();
        while get_time() - t0 < 0.012 && done < total {
            match rx.recv_timeout(std::time::Duration::from_millis(8)) {
                Ok(Loaded::Tex(n, w, h, px)) => c.add_tex(&n, w, h, &px),
                Ok(Loaded::Snd(Some((n, d)))) => c.audio.add(n, d),
                Ok(Loaded::Snd(None)) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(_) => {
                    done = total;
                    break;
                }
            }
            done += 1;
        }
        draw_loading(&mut c, done as f32 / total as f32);
        c.flush();
        c.present();
        next_frame().await;
    }
    c.load_fonts();
    let mut app = App::new(&mut c, store);

    if let Some(list) = shot {
        let out = std::env::args().last().unwrap_or_default();
        run_shots(&mut c, &mut app, &list, &out).await;
        return;
    }
    if let Some(from) = auto {
        let limit = arg("--limit").and_then(|s| s.parse().ok()).unwrap_or(60.);
        run_auto(&mut c, &mut app, from.parse().unwrap_or(1), limit).await;
        return;
    }

    loop {
        c.dt = get_frame_time().min(0.05);
        c.time += c.dt;
        read_input(&mut c);
        // Alt+Enter — окно/весь экран
        if is_key_pressed(KeyCode::Enter) && (is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt)) {
            app.store.opt.fullscreen = !app.store.opt.fullscreen;
            set_fullscreen(app.store.opt.fullscreen);
            app.store.save_options();
        }
        c.hover_click = false;
        app.update(&mut c);
        if c.inp.pressed {
            c.cursor_flash = 1.;
        }
        let rest = if c.hover_click { 0.35 } else { 0. };
        c.cursor_flash = (c.cursor_flash - c.dt * 3.).max(rest);
        c.audio.update(c.dt);
        if is_quit_requested() {
            app.save_all();
            app.quit = true;
        }
        app.draw(&mut c);
        c.draw_cursor();
        c.flush();
        c.present();
        if app.quit {
            break;
        }
        next_frame().await;
    }
}
