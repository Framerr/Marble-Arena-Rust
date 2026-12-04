use crate::{
    camera::CameraSettings,
    course::{Course, Surface},
    physics::{RADIUS, move_marble, segment_distance_squared},
};
use macroquad::math::{Vec3, vec3};

pub const HZ: u32 = 120;
pub const STEP: f32 = 1.0 / HZ as f32;
pub const MAX_PLAYERS: usize = 8;
pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
pub const FORWARD: u8 = 4;
pub const BACK: u8 = 8;
pub const BRAKE: u8 = 16;
pub const JUMP: u8 = 32;
pub const RESET: u8 = 64;
pub const RESTART: u8 = 128;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct DriveInput {
    pub buttons: u8,
    pub heading: i16,
}

impl From<u8> for DriveInput {
    fn from(buttons: u8) -> Self {
        Self {
            buttons,
            heading: 0,
        }
    }
}

impl DriveInput {
    fn direction(self) -> Vec3 {
        let axis = |positive, negative| {
            f32::from(self.buttons & positive != 0) - f32::from(self.buttons & negative != 0)
        };
        let direction = vec3(axis(RIGHT, LEFT), 0., axis(BACK, FORWARD)).normalize_or_zero();
        let angle = f32::from(self.heading) * (std::f32::consts::PI / f32::from(i16::MAX));
        let (sine, cosine) = angle.sin_cos();
        vec3(
            direction.x * cosine + direction.z * sine,
            0.,
            direction.z * cosine - direction.x * sine,
        )
    }
}

pub const STARTING_LIVES: u8 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RaceMode {
    #[default]
    Classic,
    ThreeLives,
}

impl RaceMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Clásica",
            Self::ThreeLives => "Tres vidas",
        }
    }

    pub fn starting_lives(self) -> Option<u8> {
        match self {
            Self::Classic => None,
            Self::ThreeLives => Some(STARTING_LIVES),
        }
    }
}

pub const FALL_EFFECT: usize = 5;
pub const RESET_EFFECT: usize = 6;

#[derive(Clone, Copy, Debug, Default)]
pub struct Racer {
    pub id: u8,
    pub position: Vec3,
    pub stars: u16,
    pub ticks: u32,
    pub finished: bool,
    pub respawns: u16,
    pub lives: Option<u8>,
    pub camera: CameraSettings,
    pub effects: [u8; 7],
}

impl Racer {
    pub fn eliminated(self) -> bool {
        self.lives == Some(0)
    }

    pub fn retired(self) -> bool {
        self.finished || self.eliminated()
    }
}

pub struct Marble {
    pub racer: Racer,
    velocity: Vec3,
    checkpoint: usize,
    ground: Option<usize>,
    grace: u8,
    jump_buffer: u8,
    previous_buttons: u8,
    running: bool,
    networked: bool,
}

impl Marble {
    pub fn new(id: u8, course: &Course) -> Self {
        Self {
            racer: Racer {
                id,
                position: course.start() + Vec3::Y * RADIUS,
                ..Racer::default()
            },
            velocity: Vec3::ZERO,
            checkpoint: 0,
            ground: Some(0),
            grace: 0,
            jump_buffer: 0,
            previous_buttons: 0,
            running: false,
            networked: false,
        }
    }

    pub fn multiplayer(id: u8, course: &Course, mode: RaceMode) -> Self {
        let mut marble = Self::new(id, course);
        marble.networked = true;
        marble.racer.lives = mode.starting_lives();
        marble.racer.position = marble.start_position(course);
        marble
    }

    fn start_position(&self, course: &Course) -> Vec3 {
        let mut position = course.start() + Vec3::Y * RADIUS;
        if self.networked {
            // Fill the common start line from the center out, alternating sides.
            let slot = self.racer.id - 1;
            let distance = f32::from(slot / 2) + 0.5;
            position.x += if slot.is_multiple_of(2) {
                -distance
            } else {
                distance
            };
        }
        position
    }

    fn respawn(&mut self, course: &Course, effect: usize) {
        self.racer.effects[effect] = self.racer.effects[effect].wrapping_add(1);
        if let Some(lives) = &mut self.racer.lives {
            *lives = lives.saturating_sub(1);
            if *lives == 0 {
                self.racer.ticks = 0;
                self.racer.finished = false;
                self.velocity = Vec3::ZERO;
                self.ground = None;
                return;
            }
        }
        let spawn = if self.checkpoint == 0 {
            self.start_position(course)
        } else {
            course.checkpoint(self.checkpoint) + Vec3::Y * RADIUS
        };
        self.racer.position = spawn;
        self.racer.respawns = self.racer.respawns.wrapping_add(1);
        self.velocity = Vec3::ZERO;
        self.ground = Some(self.checkpoint);
        self.grace = 0;
        self.jump_buffer = 0;
    }

    pub fn checkpoint_reached(&self) -> bool {
        self.checkpoint != 0
    }

    pub fn credit_elapsed(&mut self, ticks: u32) {
        if self.running && !self.racer.retired() {
            self.racer.ticks = self.racer.ticks.saturating_add(ticks);
        }
    }

    pub fn step(&mut self, course: &Course, input: DriveInput) {
        if self.racer.eliminated() {
            return;
        }
        let buttons = input.buttons;
        let mut pressed = buttons & !self.previous_buttons;
        self.previous_buttons = buttons;
        if self.racer.lives.is_some() && buttons & RESTART != 0 {
            pressed &= !(RESTART | RESET);
        }
        if self.racer.lives.is_none()
            && (pressed & RESTART != 0 || (pressed & RESET != 0 && self.racer.finished))
        {
            let respawns = self.racer.respawns.wrapping_add(1);
            let camera = self.racer.camera;
            let effects = self.racer.effects;
            *self = if self.networked {
                Self::multiplayer(self.racer.id, course, RaceMode::Classic)
            } else {
                Self::new(self.racer.id, course)
            };
            self.racer.camera = camera;
            self.racer.effects = effects;
            self.racer.respawns = respawns;
            self.previous_buttons = buttons;
            return;
        }
        if self.racer.finished {
            return;
        }
        self.running |= buttons & (LEFT | RIGHT | FORWARD | BACK | JUMP) != 0;
        if self.running {
            self.racer.ticks = self.racer.ticks.saturating_add(1);
        }
        if pressed & (RESET | RESTART) != 0 {
            self.respawn(course, RESET_EFFECT);
            return;
        }

        let old = self.racer.position;
        let ground = self.ground;
        if ground.is_some() && pressed & BRAKE != 0 && self.velocity.length() > 2. {
            self.racer.effects[3] = self.racer.effects[3].wrapping_add(1);
        }
        self.drive(course, input);
        let jumped = self.update_vertical(course, pressed);
        let impact = -self.velocity.y;
        let motion = move_marble(
            course.platforms,
            old,
            old + self.velocity * STEP,
            ground.filter(|_| !jumped),
        );
        self.racer.position = motion.position;
        self.ground = motion.ground;
        if ground.is_none() && self.ground.is_some() && impact > 1.5 {
            self.racer.effects[0] = self.racer.effects[0].wrapping_add(1);
            self.racer.effects[4] = (impact * 10.).min(255.) as u8;
        }
        self.velocity = motion.velocity_step / STEP;
        if let Some(index) = self.ground {
            self.visit_checkpoint(course, index);
        }

        for (index, star) in course.stars.iter().enumerate() {
            if segment_distance_squared(old, motion.position, *star) < 1.10_f32.powi(2) {
                self.racer.stars |= 1 << index;
            }
        }
        if let Some(index) = motion.ground {
            self.racer.finished = course.platforms[index].kind == Surface::Finish
                && self.racer.stars.count_ones() as usize == course.stars.len();
        }
        if motion.position.y < -15. {
            self.respawn(course, FALL_EFFECT);
        }
    }

    pub fn can_collide(&self) -> bool {
        self.racer.ticks != 0 && !self.racer.retired()
    }

    pub fn collide(&mut self, other: &mut Self, course: &Course) {
        if !self.can_collide() || !other.can_collide() {
            return;
        }
        let separation = other.racer.position - self.racer.position;
        let distance_squared = separation.length_squared();
        let diameter = 2. * RADIUS;
        if distance_squared >= diameter * diameter {
            return;
        }
        let distance = distance_squared.sqrt();
        let normal = if distance > 0.0001 {
            separation / distance
        } else if self.racer.id < other.racer.id {
            Vec3::X
        } else {
            Vec3::NEG_X
        };
        let correction = normal * ((diameter - distance) * 0.5);
        self.displace(course, -correction);
        other.displace(course, correction);
        let approaching = (self.velocity - other.velocity).dot(normal);
        if approaching > 0. {
            let strength = if self.racer.lives.is_some() {
                0.675
            } else {
                0.5
            };
            let impulse = normal * (approaching * strength);
            self.velocity = (self.velocity - impulse).clamp_length_max(32.);
            other.velocity = (other.velocity + impulse).clamp_length_max(32.);
        }
    }

    fn displace(&mut self, course: &Course, offset: Vec3) {
        let position = self.racer.position;
        let motion = move_marble(course.platforms, position, position + offset, None);
        self.racer.position = motion.position;
        self.ground = motion.ground;
    }

    fn drive(&mut self, course: &Course, input: DriveInput) {
        let buttons = input.buttons;
        let direction = input.direction();
        let grounded = self.ground.is_some();
        let traction = if grounded { 1. } else { 0.40 };
        let drag: f32 = match (grounded, buttons & BRAKE != 0) {
            (true, true) => 9.,
            (true, false) => 1.65,
            (false, _) => 0.23,
        };
        let mut horizontal = vec3(self.velocity.x, 0., self.velocity.z);
        horizontal = (horizontal + direction * (29. * traction * STEP)) * (-drag * STEP).exp();
        let on_boost = self
            .ground
            .is_some_and(|index| course.platforms[index].kind == Surface::Boost);
        if on_boost && direction.z < -0.15 && buttons & BRAKE == 0 {
            if horizontal.z > -19. {
                self.racer.effects[1] = self.racer.effects[1].wrapping_add(1);
            }
            horizontal.z = horizontal.z.min(-20.);
        }
        horizontal = horizontal.clamp_length_max(21.);
        self.velocity.x = horizontal.x;
        self.velocity.z = horizontal.z;
    }

    fn update_vertical(&mut self, course: &Course, pressed: u8) -> bool {
        if pressed & JUMP != 0 {
            self.jump_buffer = 11; // 92 ms at 120 Hz.
        }
        let jumped = self.jump_buffer != 0 && (self.ground.is_some() || self.grace != 0);
        self.jump_buffer = if jumped {
            0
        } else {
            self.jump_buffer.saturating_sub(1)
        };
        if jumped {
            let rise = self.ground.map_or(0., |index| {
                -self.velocity.z * course.platforms[index].grade()
            });
            self.velocity.y = 6.3 + rise.max(0.);
            self.grace = 0;
        } else if self.ground.is_some() {
            self.grace = 10;
        } else {
            self.grace = self.grace.saturating_sub(1);
        }
        self.velocity.y -= 21. * STEP;
        jumped
    }

    fn visit_checkpoint(&mut self, course: &Course, index: usize) {
        if index > self.checkpoint && course.platforms[index].kind == Surface::Checkpoint {
            self.checkpoint = index;
            self.racer.effects[2] = self.racer.effects[2].wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::course::COURSES;

    struct Route {
        course: usize,
        pads: &'static [usize],
        jumps: &'static [f32],
    }

    #[test]
    fn all_courses_and_both_aqueduct_routes_can_be_completed_at_racing_speed() {
        let routes = [
            Route {
                course: 0,
                pads: &[0, 1, 2, 3, 4, 5, 6, 7, 8],
                jumps: &[23.8],
            },
            Route {
                course: 1,
                pads: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                jumps: &[21.8, 55.8],
            },
            Route {
                course: 2,
                pads: &[0, 1, 2, 3, 4, 8, 9, 12],
                jumps: &[],
            },
            Route {
                course: 2,
                pads: &[0, 1, 5, 6, 7, 8, 9, 12],
                jumps: &[25.8],
            },
            Route {
                course: 3,
                pads: &[0, 1, 2, 3, 4, 5, 6, 7],
                jumps: &[],
            },
            Route {
                course: 4,
                pads: &[0, 1, 2, 3, 4, 5, 6, 7, 8],
                jumps: &[64.8],
            },
            Route {
                course: 5,
                pads: &[0, 1, 2, 3, 4, 5, 6, 7, 8],
                jumps: &[56.8],
            },
        ];

        let mut safe_time = None;
        for route in routes {
            let course = &COURSES[route.course];
            let mut marble = Marble::new(1, course);
            for _ in 0..1800 {
                let position = marble.racer.position;
                let distance = -position.z;
                let lookahead = distance - marble.velocity.z * 0.28;
                let pad = route
                    .pads
                    .iter()
                    .map(|&index| &course.platforms[index])
                    .find(|pad| lookahead <= pad.to)
                    .unwrap_or_else(|| course.finish());
                let x = pad.center_x(lookahead.max(pad.from));
                let difference = x - position.x - marble.velocity.x * 0.23;
                let steering = if difference > 0.15 {
                    RIGHT
                } else if difference < -0.15 {
                    LEFT
                } else {
                    0
                };
                let jumping = route
                    .jumps
                    .iter()
                    .any(|&begin| (begin..begin + 0.28).contains(&distance));
                marble.step(
                    course,
                    (FORWARD | steering | if jumping { JUMP } else { 0 }).into(),
                );
                if marble.racer.finished || marble.racer.respawns > 0 {
                    break;
                }
            }
            assert!(
                marble.racer.finished,
                "{} {:?}: {:?}",
                course.name, route.pads, marble.racer
            );
            assert_eq!(marble.racer.respawns, 0);
            if route.course == 2 {
                if route.jumps.is_empty() {
                    safe_time = Some(marble.racer.ticks);
                } else {
                    assert!(
                        marble.racer.ticks < safe_time.unwrap(),
                        "el atajo debe ser más rápido"
                    );
                }
            }
        }
    }

    #[test]
    fn early_jump_is_consumed_once_on_landing() {
        let course = &COURSES[0];
        let mut marble = Marble::new(1, course);
        marble.ground = None;
        marble.racer.position.y += 0.19;
        marble.velocity.y = -2.5;
        let mut jumps = 0;
        for _ in 0..180 {
            let previous = marble.velocity.y;
            marble.step(course, JUMP.into());
            jumps += usize::from(marble.velocity.y > 4. && previous <= 4.);
        }
        assert_eq!(jumps, 1);
    }

    #[test]
    fn three_life_mode_spends_a_life_on_falls_and_resets_and_keeps_elimination_final() {
        let course = &COURSES[0];
        let mut marble = Marble::multiplayer(1, course, RaceMode::ThreeLives);
        assert_eq!(marble.racer.lives, Some(3));
        marble.racer.position.y = -16.;
        marble.ground = None;
        marble.step(course, FORWARD.into());
        assert_eq!(marble.racer.lives, Some(2));
        assert_eq!(marble.racer.effects[FALL_EFFECT], 1);
        assert_eq!(marble.racer.effects[RESET_EFFECT], 0);
        marble.step(course, RESET.into());
        assert_eq!(marble.racer.lives, Some(1));
        marble.step(course, RESTART.into());
        assert_eq!(marble.racer.lives, Some(1));
        marble.step(course, RESET.into());
        assert!(marble.racer.eliminated());
        assert_eq!(marble.racer.ticks, 0);
        let stopped = marble.racer.position;
        marble.step(course, (FORWARD | JUMP | RESET).into());
        assert!(!marble.racer.finished);
        assert_eq!(marble.racer.position, stopped);
        assert_eq!(marble.racer.lives, Some(0));
        assert_eq!(marble.racer.effects[FALL_EFFECT], 1);
        assert_eq!(marble.racer.effects[RESET_EFFECT], 2);
    }

    #[test]
    fn all_network_slots_share_the_start_line_and_initial_pace() {
        for course in COURSES.iter() {
            let start = course.start();
            let mut reference = Marble::new(1, course);
            for _ in 0..30 {
                reference.step(course, FORWARD.into());
            }
            let mut lanes = Vec::new();
            for id in 1..=MAX_PLAYERS as u8 {
                let mut racer = Marble::multiplayer(id, course, RaceMode::Classic);
                let x = racer.racer.position.x;
                assert!((x - start.x).abs() + RADIUS < course.platforms[0].half);
                assert!(lanes.iter().all(|other| f32::abs(x - other) >= 2. * RADIUS));
                lanes.push(x);
                assert_eq!(racer.racer.position.z, start.z);
                for _ in 0..30 {
                    racer.step(course, FORWARD.into());
                }
                assert_eq!(racer.racer.ticks, reference.racer.ticks);
                assert_eq!(racer.racer.position.z, reference.racer.position.z);
            }
        }
    }

    #[test]
    fn blocked_restart_keeps_advancing_physics_and_time_in_three_lives() {
        let course = &COURSES[0];
        let mut reference = Marble::multiplayer(1, course, RaceMode::ThreeLives);
        let mut racer = Marble::multiplayer(1, course, RaceMode::ThreeLives);
        for tick in 0..30 {
            reference.step(course, FORWARD.into());
            let extra = if tick == 10 { RESTART | RESET } else { 0 };
            racer.step(course, (FORWARD | extra).into());
        }
        assert_eq!(racer.racer.lives, Some(STARTING_LIVES));
        assert_eq!(racer.racer.ticks, reference.racer.ticks);
        assert_eq!(racer.racer.position, reference.racer.position);
    }

    #[test]
    fn active_marbles_bounce_and_separate_but_retired_marbles_are_non_solid() {
        let course = &COURSES[0];
        let mut first = Marble::multiplayer(1, course, RaceMode::Classic);
        let mut second = Marble::multiplayer(2, course, RaceMode::Classic);
        assert!(first.racer.position.distance(second.racer.position) > RADIUS * 2.);
        first.racer.position = course.start() + vec3(-0.2, RADIUS, 0.);
        second.racer.position = course.start() + vec3(0.2, RADIUS, 0.);
        first.velocity = vec3(8., 0., 0.);
        second.velocity = vec3(-8., 0., 0.);
        first.racer.ticks = 1;
        let untouched = second.racer.position;
        first.collide(&mut second, course);
        assert_eq!(second.racer.position, untouched);
        assert_eq!(first.velocity.x, 8.);
        second.racer.ticks = 1;
        first.collide(&mut second, course);
        assert!(first.racer.position.distance(second.racer.position) >= 2. * RADIUS - 0.001);
        assert!(first.velocity.x.abs() < 0.01 && second.velocity.x.abs() < 0.01);
        second.racer.finished = true;
        second.racer.position = first.racer.position;
        let position = first.racer.position;
        first.collide(&mut second, course);
        assert_eq!(first.racer.position, position);
    }

    #[test]
    fn checkpoint_preserves_collectibles_and_clock() {
        let course = &COURSES[0];
        let mut marble = Marble::new(1, course);
        marble.racer.position = course.platforms[4].point_at(37.5) + Vec3::Y * RADIUS;
        marble.ground = Some(4);
        marble.step(course, FORWARD.into());
        let stars = marble.racer.stars;
        let ticks = marble.racer.ticks;
        marble.racer.position.y = -20.;
        marble.ground = None;
        marble.step(course, 0.into());
        assert_eq!(
            marble.racer.position,
            course.checkpoint(4) + Vec3::Y * RADIUS
        );
        assert_eq!(marble.racer.stars, stars);
        assert!(marble.racer.ticks > ticks);
        let before_reset = marble.racer.ticks;
        marble.step(course, RESET.into());
        assert_eq!(marble.racer.ticks, before_reset + 1);
        assert_eq!(marble.racer.stars, stars);
        marble.step(course, RESTART.into());
        assert_eq!(marble.racer.position, course.start() + Vec3::Y * RADIUS);
        assert_eq!(marble.racer.stars, 0);
        assert_eq!(marble.racer.ticks, 0);
    }
}
