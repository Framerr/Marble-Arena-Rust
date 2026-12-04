use crate::{
    game::{FALL_EFFECT, RESET_EFFECT, Racer},
    physics::RADIUS,
};
use macroquad::{
    audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound},
    prelude::*,
};
use std::cell::RefCell;

thread_local! {
    static SOUNDS: RefCell<Vec<Option<Sound>>> = const { RefCell::new(Vec::new()) };
}

pub async fn init() {
    let mut sounds = Vec::new();
    for (start, end, len) in [
        (160., 48., 0.12),
        (240., 840., 0.13),
        (440., 660., 0.24),
        (210., 90., 0.15),
        (660., 990., 0.15),
        (340., 95., 0.20),
        (320., 460., 0.13),
    ] {
        sounds.push(load_sound_from_bytes(&tone(start, end, len)).await.ok());
    }
    SOUNDS.with(|bank| *bank.borrow_mut() = sounds);
}

fn tone(from: f32, to: f32, seconds: f32) -> Vec<u8> {
    let hz = 44100u32;
    let samples = (seconds * hz as f32) as u32;
    let bytes = samples * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(hz.to_le_bytes());
    wav.extend((hz * 2).to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    for index in 0..samples {
        let t = index as f32 / hz as f32;
        let progress = t / seconds;
        let phase = std::f32::consts::TAU * (from * t + (to - from) * t * progress * 0.5);
        let envelope = (t / 0.008).min(1.) * (1. - progress).powi(2);
        let value = ((phase.sin() + 0.24 * (phase * 2.).sin()) * envelope * 15000.) as i16;
        wav.extend(value.to_le_bytes());
    }
    wav
}

struct Pulse {
    position: Vec3,
    elapsed: f32,
    effect: usize,
    strength: f32,
}

#[derive(Default)]
pub struct Feedback {
    previous: Option<Racer>,
    pub star_pulse: f32,
    pulses: Vec<Pulse>,
}

impl Feedback {
    pub fn draw(&mut self, local: Racer, stars: &[Vec3], dt: f32, reduced: bool) {
        self.star_pulse = (self.star_pulse - dt * 3.).max(0.);
        if let Some(old) = self.previous.filter(|old| old.id == local.id) {
            // The simulation emits the same counters on every course.
            for (counter, effect) in [
                (0, 0),
                (1, 1),
                (2, 2),
                (3, 3),
                (FALL_EFFECT, 5),
                (RESET_EFFECT, 6),
            ] {
                if old.effects[counter] != local.effects[counter] {
                    let strength = if effect == 0 {
                        (f32::from(local.effects[4]) / 150.).clamp(0.2, 1.)
                    } else {
                        0.65
                    };
                    self.emit(
                        effect,
                        local.position - Vec3::Y * (RADIUS - 0.035),
                        strength,
                    );
                }
            }
            for (index, &star) in stars.iter().enumerate() {
                if (local.stars & !old.stars) & (1 << index) != 0 {
                    self.star_pulse = 1.;
                    self.emit(4, star, 0.65);
                }
            }
        }
        self.previous = Some(local);
        for pulse in &mut self.pulses {
            pulse.elapsed += dt;
            let progress = (pulse.elapsed / 0.32).min(1.);
            let mut color = match pulse.effect {
                1 => ORANGE,
                2 => SKYBLUE,
                4 => GOLD,
                _ => WHITE,
            };
            color.a = (1. - progress) * pulse.strength;
            if reduced {
                continue;
            }
            let radius = if pulse.effect == 2 {
                0.6 + progress * 2.
            } else {
                0.22 + progress * pulse.strength
            };
            for index in 0..24 {
                let edge = |i| {
                    let angle = i as f32 * std::f32::consts::TAU / 24.;
                    pulse.position + vec3(angle.cos(), 0., angle.sin()) * radius
                };
                draw_line_3d(edge(index), edge(index + 1), color);
            }
            if pulse.effect == 1 {
                draw_line_3d(local.position, pulse.position, color);
            }
        }
        self.pulses.retain(|pulse| pulse.elapsed < 0.32);
    }

    fn emit(&mut self, effect: usize, position: Vec3, strength: f32) {
        SOUNDS.with(|bank| {
            if let Some(Some(sound)) = bank.borrow().get(effect) {
                play_sound(
                    sound,
                    PlaySoundParams {
                        looped: false,
                        volume: strength * 0.40,
                    },
                );
            }
        });
        self.pulses.push(Pulse {
            position,
            elapsed: 0.,
            effect,
            strength,
        });
    }
}
