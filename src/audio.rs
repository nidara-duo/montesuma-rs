//! Музыка и звуки: громкости из `Vol.cfg`, панорама, приглушение музыки.

use kira::sound::static_sound::StaticSoundData;
use kira::sound::streaming::{StreamingSoundData, StreamingSoundHandle};
use kira::sound::{FromFileError, PlaybackState};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Copy, Default)]
struct Vol {
    volume: f32,
    pan: f32,
    duck: Option<(f32, f32)>,
}

pub struct Audio {
    mgr: Option<AudioManager<DefaultBackend>>,
    sounds: HashMap<String, StaticSoundData>,
    vols: HashMap<String, Vol>,
    music_dir: PathBuf,
    track: Option<u8>,
    cycle: usize,
    music: Option<StreamingSoundHandle<FromFileError>>,
    duckers: Vec<(f32, f32)>,
    duck: f32,
    sent: f32,
    last: HashMap<String, f64>,
    clock: f64,
    pub sound_volume: f32,
    pub music_volume: f32,
    pub pan_factor: f32,
    pub music_amplify: f32,
}

fn db(amp: f32) -> Decibels {
    if amp <= 0.0005 { Decibels::SILENCE } else { Decibels(20. * amp.log10()) }
}
fn tween(sec: f32) -> Tween {
    Tween { duration: Duration::from_secs_f32(sec), ..Default::default() }
}

fn parse_vol(text: &str) -> HashMap<String, Vol> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix('"') else { continue };
        let Some((name, rest)) = rest.split_once('"') else { continue };
        let w: Vec<&str> = rest.split_whitespace().collect();
        let num = |i: usize| w.get(i).and_then(|s| s.parse::<f32>().ok());
        let mut v = Vol { volume: num(0).unwrap_or(1.), ..Default::default() };
        for i in 0..w.len() {
            match w[i] {
                "Pan" => v.pan = num(i + 1).unwrap_or(0.),
                "Music" => v.duck = num(i + 1).zip(num(i + 2)),
                _ => {}
            }
        }
        let mut n = name.to_lowercase().replace(".wav", "");
        if n == "treasury" {
            n = "treasure".into(); // файл называется Treasure.ogg
        }
        out.insert(n, v);
    }
    out
}

impl Audio {
    pub fn new(root: &Path, mute: bool) -> Audio {
        let mgr = if mute {
            None
        } else {
            AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
                .map_err(|e| eprintln!("звук недоступен: {e}"))
                .ok()
        };
        Audio {
            mgr,
            sounds: HashMap::new(),
            vols: parse_vol(&crate::parse::read_text(&root.join("Data/Sfx/Vol.cfg"))),
            music_dir: root.join("Music"),
            track: None,
            cycle: 0,
            music: None,
            duckers: vec![],
            duck: 1.,
            sent: -1.,
            last: HashMap::new(),
            clock: 0.,
            sound_volume: 0.75,
            music_volume: 1.,
            pan_factor: 0.75,
            music_amplify: 0.75,
        }
    }
    pub fn decode(path: &Path) -> Option<(String, StaticSoundData)> {
        let name = path.file_stem()?.to_str()?.to_lowercase();
        match StaticSoundData::from_file(path) {
            Ok(d) => Some((name, d)),
            Err(e) => {
                eprintln!("звук {name}: {e}");
                None
            }
        }
    }
    pub fn add(&mut self, name: String, d: StaticSoundData) {
        self.sounds.insert(name, d);
    }
    pub fn play(&mut self, name: &str, x: Option<f32>) {
        let key = name.to_lowercase();
        // один и тот же звук не чаще раза в 40 мс — иначе взрывы режут слух
        if self.last.get(&key).is_some_and(|t| self.clock - t < 0.04) {
            return;
        }
        let v = self.vols.get(&key).copied().unwrap_or(Vol { volume: 1., ..Default::default() });
        self.last.insert(key.clone(), self.clock);
        if let Some(d) = v.duck {
            self.duckers.push(d);
        }
        let amp = v.volume * self.sound_volume;
        if amp <= 0.001 {
            return;
        }
        if let (Some(m), Some(s)) = (self.mgr.as_mut(), self.sounds.get(&key)) {
            let pan = x.map_or(0., |x| (x - 512.) / 512. * v.pan * self.pan_factor).clamp(-1., 1.);
            let _ = m.play(s.volume(db(amp)).panning(pan));
        }
    }
    /// 0 — игра (3 мелодии по кругу), 1 — меню, 2 — сюжет, 3 — бонус-уровень.
    pub fn music(&mut self, track: u8) {
        if self.track != Some(track) {
            self.track = Some(track);
            self.start();
        }
    }
    fn start(&mut self) {
        if let Some(mut h) = self.music.take() {
            h.stop(tween(0.6));
        }
        let file = match self.track {
            Some(0) => {
                self.cycle = self.cycle % 3 + 1;
                format!("gameplay{}.ogg", self.cycle)
            }
            Some(1) => "mainmenu.ogg".into(),
            Some(2) => "storyline.ogg".into(),
            Some(3) => "bonuslevel.ogg".into(),
            _ => return,
        };
        let Some(m) = self.mgr.as_mut() else { return };
        match StreamingSoundData::from_file(self.music_dir.join(&file)) {
            Ok(d) => {
                let amp = self.music_volume * self.music_amplify * self.duck;
                let mut d = d.volume(db(amp)).fade_in_tween(tween(0.5));
                if self.track != Some(0) {
                    d = d.loop_region(0.0..);
                }
                self.sent = amp;
                self.music = m.play(d).map_err(|e| eprintln!("музыка {file}: {e}")).ok();
            }
            Err(e) => eprintln!("музыка {file}: {e}"),
        }
    }
    pub fn update(&mut self, dt: f32) {
        self.clock += dt as f64;
        for d in self.duckers.iter_mut() {
            d.0 -= dt;
        }
        self.duckers.retain(|d| d.0 > 0.);
        let target = self.duckers.iter().map(|d| d.1).fold(1., f32::min);
        let speed = if target < self.duck { 6. } else { 1.2 };
        self.duck += (target - self.duck).clamp(-speed * dt, speed * dt);
        let amp = self.music_volume * self.music_amplify * self.duck;
        if (amp - self.sent).abs() > 0.004 || (amp == 0. && self.sent != 0.) {
            self.sent = amp;
            if let Some(h) = self.music.as_mut() {
                h.set_volume(db(amp), tween(0.05));
            }
        }
        if self.track == Some(0) && self.music.as_ref().is_some_and(|h| h.state() == PlaybackState::Stopped) {
            self.start();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn volumes() {
        let v = super::parse_vol("\"Bad.wav\" 1.0 Pan 0 Pan 0 Music 4.0 0.01\n\"Treasury.wav\" 1.0 Pan 0\n# \"X.wav\" 1");
        assert_eq!(v["bad"].duck, Some((4.0, 0.01)));
        assert!(v.contains_key("treasure") && v.len() == 2);
    }
}
