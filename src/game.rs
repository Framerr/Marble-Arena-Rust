use macroquad::math::{Vec3, vec3};

pub const HZ: u32 = 120;
pub const STEP: f32 = 1.0 / HZ as f32;
pub const RADIUS: f32 = 0.46;
pub const MAX_PLAYERS: usize = 8;
pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
pub const FORWARD: u8 = 4;
pub const BACK: u8 = 8;
pub const BRAKE: u8 = 16;
pub const JUMP: u8 = 32;
pub const RESET: u8 = 64;
pub const RESTART: u8 = 128;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Track,
    Start,
    Checkpoint,
    Boost,
    Finish,
}

pub struct Platform {
    pub x: f32,
    pub half: f32,
    pub from: f32,
    pub to: f32,
    pub low: f32,
    pub high: f32,
    pub kind: Surface,
}

impl Platform {
    pub fn height(&self, distance: f32) -> f32 {
        self.low
            + (self.high - self.low)
                * ((distance - self.from) / (self.to - self.from)).clamp(0., 1.)
    }

    fn supports(&self, p: Vec3) -> bool {
        (p.x - self.x).abs() <= self.half + 0.12
            && (-p.z >= self.from - 0.12 && -p.z <= self.to + 0.12)
    }

    fn center(&self) -> Vec3 {
        let distance = (self.from + self.to) / 2.;
        vec3(self.x, self.height(distance) + RADIUS, -distance)
    }
}

const fn pad(x: f32, width: f32, from: f32, to: f32, height: f32, kind: Surface) -> Platform {
    Platform {
        x,
        half: width / 2.,
        from,
        to,
        low: height,
        high: height,
        kind,
    }
}

const fn ramp(x: f32, width: f32, from: f32, to: f32, low: f32, high: f32) -> Platform {
    Platform {
        x,
        half: width / 2.,
        from,
        to,
        low,
        high,
        kind: Surface::Track,
    }
}

use Surface::{Boost, Checkpoint, Finish, Start, Track};

pub struct Course {
    pub name: &'static str,
    pub description: &'static str,
    pub platforms: &'static [Platform],
    pub stars: &'static [Vec3],
}

pub static COURSES: [Course; 2] = [
    Course {
        name: "Jardines elevados",
        description: "Rampas, un salto y una pasarela en zigzag.",
        platforms: &[
            pad(0., 9., -5., 7., 0., Start),
            ramp(0., 5., 7., 17., 0., 2.),
            pad(0., 5., 17., 21., 2., Track),
            pad(0., 5., 21., 25., 2., Boost),
            pad(0., 10., 30.5, 44., 1.5, Checkpoint),
            pad(3., 3.2, 44., 51., 1.5, Track),
            pad(0., 9.2, 51., 59., 1.5, Track),
            ramp(-3., 3.2, 59., 69., 1.5, 0.),
            pad(-3., 7., 69., 78., 0., Finish),
        ],
        stars: &[
            vec3(0., 0.7, -4.),
            vec3(0., 2.7, -19.),
            vec3(0., 2.2, -37.5),
            vec3(3., 2.2, -48.),
            vec3(-3., 1.8, -62.),
        ],
    },
    Course {
        name: "Cañón de cobalto",
        description: "Dos saltos, una bajada rápida y una llegada estrecha.",
        platforms: &[
            pad(0., 9., -5., 7., 0., Start),
            ramp(0., 4.5, 7., 18., 0., 3.),
            pad(0., 4.5, 18., 23., 3., Boost),
            pad(0., 8., 29.5, 40., 2., Checkpoint),
            ramp(0., 3.5, 40., 50., 2., -1.),
            pad(0., 4.5, 50., 53., -1., Track),
            pad(0., 4.5, 53., 57., -1., Boost),
            pad(0., 8.5, 63., 77., -1.5, Checkpoint),
            pad(2.4, 2.8, 77., 83., -1.5, Track),
            pad(2.4, 6., 83., 92., -1.5, Finish),
        ],
        stars: &[
            vec3(0., 0.7, -4.),
            vec3(0., 3.4, -17.),
            vec3(0., 2.7, -37.5),
            vec3(0., -0.3, -51.),
            vec3(0., -0.8, -70.),
            vec3(2.4, -0.8, -79.),
        ],
    },
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Racer {
    pub id: u8,
    pub position: Vec3,
    pub stars: u16,
    pub ticks: u32,
    pub finished: bool,
    pub respawns: u16,
}

pub struct Marble {
    pub racer: Racer,
    velocity: Vec3,
    checkpoint: usize,
    grounded: bool,
    grace: u8,
    previous_buttons: u8,
    running: bool,
}

impl Marble {
    pub fn new(id: u8, course: &Course) -> Self {
        Self {
            racer: Racer {
                id,
                position: course.platforms[0].center(),
                ..Racer::default()
            },
            velocity: Vec3::ZERO,
            checkpoint: 0,
            grounded: true,
            grace: 0,
            previous_buttons: 0,
            running: false,
        }
    }

    fn respawn(&mut self, course: &Course) {
        self.racer.position = course.platforms[self.checkpoint].center();
        self.racer.respawns = self.racer.respawns.wrapping_add(1);
        self.velocity = Vec3::ZERO;
        self.grounded = true;
        self.grace = 0;
    }

    pub fn step(&mut self, course: &Course, buttons: u8) {
        let pressed = buttons & !self.previous_buttons;
        self.previous_buttons = buttons;
        if pressed & RESTART != 0 || (pressed & RESET != 0 && self.racer.finished) {
            let respawns = self.racer.respawns.wrapping_add(1);
            *self = Self::new(self.racer.id, course);
            self.racer.respawns = respawns;
            self.previous_buttons = buttons;
            return;
        }
        if pressed & RESET != 0 {
            self.respawn(course);
            return;
        }
        if self.racer.finished {
            return;
        }
        self.running |= buttons & (LEFT | RIGHT | FORWARD | BACK | JUMP) != 0;
        if self.running {
            self.racer.ticks = self.racer.ticks.saturating_add(1);
        }

        let axis = |positive, negative| {
            f32::from(buttons & positive != 0) - f32::from(buttons & negative != 0)
        };
        let direction = vec3(axis(RIGHT, LEFT), 0., axis(BACK, FORWARD)).normalize_or_zero();
        let old = self.racer.position;
        let traction = if self.grounded { 1. } else { 0.40 };
        let drag: f32 = if self.grounded && buttons & BRAKE != 0 {
            9.
        } else if self.grounded {
            1.65
        } else {
            0.23
        };
        let mut horizontal = vec3(self.velocity.x, 0., self.velocity.z);
        horizontal = (horizontal + direction * (29. * traction * STEP)) * (-drag * STEP).exp();
        let boost = self.grounded
            && course.platforms.iter().any(|pad| {
                pad.kind == Boost && pad.supports(old) && (pad.high + RADIUS - old.y).abs() < 0.12
            });
        if boost && buttons & FORWARD != 0 && buttons & BRAKE == 0 {
            horizontal.z = horizontal.z.min(-20.);
        }
        horizontal = horizontal.clamp_length_max(21.);
        self.velocity.x = horizontal.x;
        self.velocity.z = horizontal.z;

        let jumped = pressed & JUMP != 0 && (self.grounded || self.grace != 0);
        if jumped {
            self.velocity.y = 6.3;
            self.grace = 0;
        } else if self.grounded {
            self.grace = 10;
        } else {
            self.grace = self.grace.saturating_sub(1);
        }
        self.velocity.y -= 21. * STEP;
        let mut next = old + self.velocity * STEP;

        let top = course
            .platforms
            .iter()
            .enumerate()
            .filter(|(_, pad)| self.velocity.y <= 0. && pad.supports(next))
            .map(|(index, pad)| (index, pad.height(-next.z) + RADIUS))
            .filter(|&(_, height)| {
                let tolerance = if self.grounded { 0.07 } else { 0.001 };
                let step_down = if self.grounded { 0.09 } else { 0. };
                old.y + tolerance >= height && next.y - step_down <= height
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));

        self.grounded = top.is_some();
        if let Some((index, height)) = top {
            next.y = height;
            self.velocity.y = 0.;
            if course.platforms[index].kind == Checkpoint && index > self.checkpoint {
                self.checkpoint = index;
            }
        }
        self.racer.position = next;
        for (index, star) in course.stars.iter().enumerate() {
            if next.distance_squared(*star) < 1.10_f32.powi(2) {
                self.racer.stars |= 1 << index;
            }
        }
        if let Some((index, _)) = top {
            self.racer.finished = course.platforms[index].kind == Finish
                && self.racer.stars.count_ones() as usize == course.stars.len();
        }
        if next.y < -15. {
            self.respawn(course);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_courses_can_be_completed_from_spawn_using_controls() {
        for (index, course) in COURSES.iter().enumerate() {
            let mut marble = Marble::new(1, course);
            for _ in 0..4000 {
                let p = marble.racer.position;
                let distance = -p.z;
                let target = match (index, distance) {
                    (0, 37.5..51.2) => 3.,
                    (0, 51.2..) => -3.,
                    (1, 70.5..) => 2.4,
                    _ => 0.,
                };
                let difference = target - p.x - marble.velocity.x * 0.20;
                let steering = if difference > 0.19 {
                    RIGHT
                } else if difference < -0.19 {
                    LEFT
                } else {
                    0
                };
                let jump = [(0, 23.8..24.8), (1, 21.8..22.8), (1, 55.8..56.8)]
                    .iter()
                    .any(|(course, range)| *course == index && range.contains(&distance));
                let forward =
                    if index == 0 && (51.2..58.5).contains(&distance) && difference.abs() > 0.55 {
                        BRAKE
                    } else {
                        FORWARD
                    };
                marble.step(course, forward | steering | if jump { JUMP } else { 0 });
                if marble.racer.finished {
                    break;
                }
            }
            assert!(marble.racer.finished, "{}: {:?}", course.name, marble.racer);
        }
    }

    #[test]
    fn checkpoint_preserves_collectibles_and_clock() {
        let course = &COURSES[0];
        let mut marble = Marble::new(1, course);
        marble.racer.position = course.platforms[4].center();
        marble.step(course, FORWARD);
        let stars = marble.racer.stars;
        let ticks = marble.racer.ticks;
        marble.racer.position.y = -20.;
        marble.step(course, 0);
        assert_eq!(marble.racer.position, course.platforms[4].center());
        assert_eq!(marble.racer.stars, stars);
        assert!(marble.racer.ticks > ticks);
        marble.step(course, RESTART);
        assert_eq!(marble.racer.position, course.platforms[0].center());
        assert_eq!(marble.racer.stars, 0);
        assert_eq!(marble.racer.ticks, 0);
    }
}
