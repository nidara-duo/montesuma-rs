//! Частицы, всплывающие надписи, молнии, кольца.

use crate::ctx::*;
use crate::parse::{Align, Blend};
use macroquad::prelude::*;

#[derive(Clone)]
pub struct Part {
    pub tex: &'static str,
    pub src: [f32; 4],
    pub pos: Vec2,
    pub vel: Vec2,
    pub grav: f32,
    pub drag: f32,
    pub size: [f32; 2],
    pub ang: f32,
    pub spin: f32,
    pub color: Rgba,
    pub t: f32,
    pub life: f32,
    pub z: f32,
    pub blend: Blend,
}

pub struct Float {
    pub text: String,
    pub pos: Vec2,
    pub vel: Vec2,
    pub t: f32,
    pub life: f32,
    pub fade: f32,
    pub font: usize,
    pub size: f32,
    pub color: Rgba,
    pub swell: f32,
    pub pulse: bool,
    pub z: f32,
}

struct Bolt {
    a: Vec2,
    b: Vec2,
    t: f32,
    life: f32,
    width: f32,
    color: Rgba,
    row: f32,
}

#[derive(Default)]
pub struct Vfx {
    pub parts: Vec<Part>,
    pub floats: Vec<Float>,
    bolts: Vec<Bolt>,
}

pub fn cell16(i: usize) -> [f32; 4] {
    let (x, y) = ((i % 4) as f32 * 64., (i / 4 % 4) as f32 * 64.);
    [x, y, x + 64., y + 64.]
}

impl Vfx {
    pub fn update(&mut self, dt: f32) {
        for p in self.parts.iter_mut() {
            p.t += dt;
            if p.t > 0. {
                p.vel.y += p.grav * dt;
                p.vel *= (1. - p.drag * dt).max(0.);
                p.pos += p.vel * dt;
                p.ang += p.spin * dt;
            }
        }
        self.parts.retain(|p| p.t < p.life);
        for f in self.floats.iter_mut() {
            f.t += dt;
            if f.t > 0. {
                f.pos += f.vel * dt;
            }
        }
        self.floats.retain(|f| f.t < f.life);
        for b in self.bolts.iter_mut() {
            b.t += dt;
        }
        self.bolts.retain(|b| b.t < b.life);
    }
    pub fn draw(&self, c: &mut Ctx) {
        for p in self.parts.iter().filter(|p| p.t >= 0.) {
            let k = p.t / p.life;
            let s = p.size[0] + (p.size[1] - p.size[0]) * k;
            let a = if k < 0.15 { k / 0.15 } else { 1. - (k - 0.15) / 0.85 };
            c.spr(p.tex, p.src, p.pos, vec2(s, s), p.ang, p.z, p.blend, fade(p.color, p.color[3] * a));
        }
        for b in self.bolts.iter().filter(|b| b.t >= 0.) {
            let d = b.b - b.a;
            let len = d.length().max(1.);
            let n = vec2(-d.y, d.x) / len * b.width * 0.5;
            let u = b.t * 900.;
            let row = (b.row + (b.t * 24.).floor()) % 4. * 64.;
            let uv = src_pts([u, row + 4., u + len, row + 60.]);
            let k = 1. - b.t / b.life;
            let t = c.tid("lightning");
            for _ in 0..2 {
                c.quad(t, [b.a - n, b.b - n, b.b + n, b.a + n], uv, -40., Blend::Add, fade(b.color, k));
            }
        }
        for f in self.floats.iter().filter(|f| f.t >= 0.) {
            let mut s = f.size;
            if f.t < 0.12 {
                s *= f.t / 0.12 * f.swell;
            } else if f.t < 0.3 {
                s *= f.swell + (1. - f.swell) * (f.t - 0.12) / 0.18;
            } else if f.pulse {
                s *= 1. + 0.05 * (f.t * 8.4).sin();
            }
            let a = ((f.life - f.t) / f.fade).min(1.);
            let shade = ts(f.font, s, [0., 0., 0., 0.55 * a], Align::Center);
            c.text_c(&f.text, f.pos + vec2(2., 3.), f.z + 0.1, shade);
            c.text_c(&f.text, f.pos, f.z, ts(f.font, s, fade(f.color, f.color[3] * a), Align::Center));
        }
    }

    pub fn burst(&mut self, c: &mut Ctx, tex: &'static str, at: Vec2, color: Rgba, n: usize, speed: f32, size: f32, life: f32) {
        let n = if c.hq { n } else { n / 2 };
        let src = c.full(tex);
        for _ in 0..n {
            let a = c.rng.range(0., std::f32::consts::TAU);
            let v = Vec2::from_angle(a) * speed * c.rng.range(0.25, 1.);
            self.parts.push(Part {
                tex,
                src,
                pos: at + v * 0.05,
                vel: v,
                grav: 300.,
                drag: 1.5,
                size: [size * c.rng.range(0.6, 1.2), size * 0.2],
                ang: a,
                spin: c.rng.range(-4., 4.),
                color,
                t: 0.,
                life: life * c.rng.range(0.6, 1.1),
                z: -20.,
                blend: Blend::Add,
            });
        }
    }
    /// Одна вспышка/кольцо, меняющая размер.
    pub fn flash(&mut self, c: &Ctx, tex: &'static str, at: Vec2, color: Rgba, size: [f32; 2], life: f32) {
        let src = c.full(tex);
        self.parts.push(Part {
            tex,
            src,
            pos: at,
            vel: Vec2::ZERO,
            grav: 0.,
            drag: 0.,
            size,
            ang: 0.,
            spin: 0.6,
            color,
            t: life * 0.1,
            life,
            z: -21.,
            blend: Blend::Add,
        });
    }
    /// Клубы из атласа 4×4 (песок, дым, огонь).
    #[allow(clippy::too_many_arguments)]
    pub fn puff(&mut self, c: &mut Ctx, tex: &'static str, at: Vec2, vel: Vec2, grav: f32, color: Rgba, size: [f32; 2], life: f32, blend: Blend) {
        let i = c.rng.below(16);
        self.parts.push(Part {
            tex,
            src: cell16(i),
            pos: at,
            vel,
            grav,
            drag: 0.6,
            size,
            ang: c.rng.range(0., 6.),
            spin: c.rng.range(-2., 2.),
            color,
            t: 0.,
            life,
            z: -19.,
            blend,
        });
    }
    pub fn bolt(&mut self, c: &mut Ctx, a: Vec2, b: Vec2, color: Rgba, width: f32, life: f32, delay: f32) {
        self.bolts.push(Bolt { a, b, t: -delay, life, width, color, row: c.rng.below(4) as f32 });
    }
    pub fn score(&mut self, at: Vec2, n: i32, rank: i32) {
        self.floats.push(Float {
            text: n.to_string(),
            pos: at,
            vel: vec2(0., -50.),
            t: 0.,
            life: 1.,
            fade: 0.5,
            font: 2,
            size: (0.72 + rank as f32 * 0.04).min(1.3),
            color: rgba(255, 255, 80, 255),
            swell: 1.3,
            pulse: false,
            z: -45.,
        });
    }
    pub fn message(&mut self, text: &str, at: Vec2, color: Rgba, size: f32, life: f32) {
        // новая крупная надпись вытесняет прежнюю на том же месте
        for f in self.floats.iter_mut().filter(|f| f.pulse && (f.pos - at).length() < 60.) {
            f.life = f.life.min(f.t + 0.15);
            f.fade = 0.15;
        }
        self.floats.push(Float {
            text: text.to_string(),
            pos: at,
            vel: Vec2::ZERO,
            t: 0.,
            life,
            fade: 0.4,
            font: 2,
            size,
            color,
            swell: 1.25,
            pulse: true,
            z: -60.,
        });
    }
}
