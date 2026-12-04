use crate::game::Racer;
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum CameraMode {
    #[default]
    Fixed,
    Manual,
}

impl CameraMode {
    pub fn toggled(self) -> Self {
        match self {
            Self::Fixed => Self::Manual,
            Self::Manual => Self::Fixed,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fixed => "Fija",
            Self::Manual => "Manual",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct CameraSettings {
    pub manual: bool,
    pub heading: i16,
    pub pitch: u8,
    pub zoom: u8,
}

impl CameraSettings {
    pub fn from_wire(manual: u8, heading: i16, pitch: u8, zoom: u8) -> Option<Self> {
        match manual {
            0 if heading == 0 && pitch == 0 && zoom == 0 => Some(Self::default()),
            1 if (28..=137).contains(&pitch) && (50..=190).contains(&zoom) => Some(Self {
                manual: true,
                heading,
                pitch,
                zoom,
            }),
            _ => None,
        }
    }
}

pub struct CameraRig {
    pub mode: CameraMode,
    captured: bool,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    focus: Vec3,
    respawns: Option<u16>,
    preview_offset: f32,
}

impl CameraRig {
    pub fn new(preview_offset: f32) -> Self {
        Self {
            mode: CameraMode::Fixed,
            captured: false,
            yaw: 0.,
            pitch: 0.55,
            zoom: 11.,
            focus: Vec3::ZERO,
            respawns: None,
            preview_offset,
        }
    }

    pub fn release_cursor(&mut self) {
        if self.captured {
            set_cursor_grab(false);
            show_mouse(true);
            self.captured = false;
        }
    }

    pub fn read_controls(&mut self, can_capture: bool) {
        if is_key_pressed(KeyCode::C) {
            self.mode = self.mode.toggled();
            self.reset_follow();
        }
        if self.mode != CameraMode::Manual || !can_capture {
            self.release_cursor();
            return;
        }
        if !self.captured {
            set_cursor_grab(true);
            show_mouse(false);
            self.captured = true;
        } else {
            // Macroquad accumulates relative motion while grabbed. Convert its normalized delta to logical pixels.
            let delta = -mouse_delta_position() * vec2(screen_width(), screen_height()) * 0.5;
            self.yaw = (self.yaw - delta.x * 0.006 + PI).rem_euclid(TAU) - PI;
            self.pitch = (self.pitch + delta.y * 0.005).clamp(0.28, 1.37);
        }
        self.zoom = (self.zoom * (-0.12 * mouse_wheel().1).exp()).clamp(5., 19.);
    }

    pub fn heading(&self) -> i16 {
        match self.mode {
            CameraMode::Fixed => 0,
            CameraMode::Manual => (self.yaw * (f32::from(i16::MAX) / PI)).round() as i16,
        }
    }

    pub fn settings(&self) -> CameraSettings {
        if self.mode == CameraMode::Manual {
            CameraSettings {
                manual: true,
                heading: self.heading(),
                pitch: (self.pitch * 100.).round() as u8,
                zoom: (self.zoom * 10.).round() as u8,
            }
        } else {
            CameraSettings::default()
        }
    }

    pub fn mirror(&mut self, settings: CameraSettings) {
        let mode = if settings.manual {
            CameraMode::Manual
        } else {
            CameraMode::Fixed
        };
        if self.mode != mode {
            self.reset_follow();
        }
        self.mode = mode;
        if settings.manual {
            self.yaw = f32::from(settings.heading) * (PI / f32::from(i16::MAX));
            self.pitch = f32::from(settings.pitch) / 100.;
            self.zoom = f32::from(settings.zoom) / 10.;
        }
    }

    pub fn reset_follow(&mut self) {
        self.respawns = None;
    }

    pub fn follow(&mut self, local: Racer, dt: f32) -> Camera3D {
        let target = match self.mode {
            CameraMode::Fixed => vec3(
                local.position.x * 0.77 + self.preview_offset,
                local.position.y.max(-2.),
                local.position.z,
            ),
            CameraMode::Manual => local.position,
        };
        if self.respawns != Some(local.respawns) {
            self.focus = target;
            self.respawns = Some(local.respawns);
        }
        self.focus = self.focus.lerp(target, 1. - (-12. * dt).exp());

        let (position, target) = match self.mode {
            CameraMode::Fixed => (
                self.focus + vec3(0., 6.1, 8.6),
                self.focus + vec3(0., -0.5, -4.8),
            ),
            CameraMode::Manual => {
                let (sine, cosine) = self.pitch.sin_cos();
                let offset = Quat::from_rotation_y(self.yaw) * vec3(0., sine, cosine) * self.zoom;
                (self.focus + offset, self.focus + Vec3::Y * 0.25)
            }
        };
        Camera3D {
            position,
            target,
            up: Vec3::Y,
            fovy: 52.,
            z_far: 190.,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_camera_keeps_its_original_framing_while_the_manual_orbit_turns() {
        let local = Racer {
            position: vec3(2., 4., -12.),
            ..Racer::default()
        };
        let mut rig = CameraRig::new(0.);
        let fixed = rig.follow(local, 0.);
        let focus = vec3(2. * 0.77, 4., -12.);
        assert_eq!(fixed.position, focus + vec3(0., 6.1, 8.6));
        assert_eq!(fixed.target, focus + vec3(0., -0.5, -4.8));
        rig.mode = CameraMode::Manual;
        rig.respawns = None;
        rig.yaw = PI / 2.;
        let orbital = rig.follow(local, 0.);
        assert!(orbital.position.x > local.position.x);
        assert!((orbital.position.z - local.position.z).abs() < 0.0001);
        assert_eq!(rig.heading(), 16384);
        assert_eq!(orbital.target, local.position + Vec3::Y * 0.25);
    }
}
