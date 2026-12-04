use macroquad::math::{Vec3, vec3};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Track,
    Start,
    Checkpoint,
    Boost,
    Finish,
}

pub const PLATFORM_DEPTH: f32 = 0.72;

pub struct Platform {
    pub from: f32,
    pub to: f32,
    pub half: f32,
    pub kind: Surface,
    start_x: f32,
    end_x: f32,
    low: f32,
    high: f32,
}

impl Platform {
    pub fn corners(&self) -> [Vec3; 8] {
        let offset = Vec3::X * self.half;
        let near = self.point_at(self.from);
        let far = self.point_at(self.to);
        let [a, b, c, d] = [near - offset, near + offset, far + offset, far - offset];
        let depth = Vec3::Y * PLATFORM_DEPTH;
        [a, b, c, d, a - depth, b - depth, c - depth, d - depth]
    }

    pub fn center_x(&self, distance: f32) -> f32 {
        self.start_x + (self.end_x - self.start_x) * self.progress(distance)
    }

    pub fn height(&self, distance: f32) -> f32 {
        self.low + (self.high - self.low) * self.progress(distance)
    }

    pub fn contains(&self, position: Vec3, margin: f32) -> bool {
        let distance = -position.z;
        (self.from..=self.to).contains(&distance)
            && (position.x - self.center_x(distance)).abs() <= self.half + margin
    }

    pub fn point_at(&self, distance: f32) -> Vec3 {
        vec3(self.center_x(distance), self.height(distance), -distance)
    }

    pub fn grade(&self) -> f32 {
        (self.high - self.low) / (self.to - self.from)
    }

    fn progress(&self, distance: f32) -> f32 {
        // Extending the same affine plane lets the collision sweep clip the real footprint.
        (distance - self.from) / (self.to - self.from)
    }
}

const fn pad(x: f32, width: f32, from: f32, to: f32, height: f32, kind: Surface) -> Platform {
    Platform {
        start_x: x,
        end_x: x,
        half: width / 2.,
        from,
        to,
        low: height,
        high: height,
        kind,
    }
}

const fn slope(x: [f32; 2], width: f32, distance: [f32; 2], height: [f32; 2]) -> Platform {
    Platform {
        start_x: x[0],
        end_x: x[1],
        half: width / 2.,
        from: distance[0],
        to: distance[1],
        low: height[0],
        high: height[1],
        kind: Surface::Track,
    }
}

use Surface::{Boost, Checkpoint, Finish, Start, Track};

#[derive(Clone, Copy)]
pub struct Launch {
    pub takeoff: usize,
    pub landing: usize,
    pub action: LaunchAction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LaunchAction {
    Jump,
    Drop,
}

impl Launch {
    const fn jump(takeoff: usize, landing: usize) -> Self {
        Self {
            takeoff,
            landing,
            action: LaunchAction::Jump,
        }
    }

    const fn drop(takeoff: usize, landing: usize) -> Self {
        Self {
            takeoff,
            landing,
            action: LaunchAction::Drop,
        }
    }
}

pub struct Course {
    pub name: &'static str,
    pub record_file: &'static str,
    pub description: &'static str,
    pub difficulty: &'static str,
    pub accent: [u8; 3],
    pub platforms: &'static [Platform],
    pub stars: &'static [Vec3],
    pub launches: &'static [Launch],
}

impl Course {
    pub fn start(&self) -> Vec3 {
        let pad = &self.platforms[0];
        pad.point_at(f32::midpoint(pad.from, pad.to))
    }

    pub fn checkpoint(&self, index: usize) -> Vec3 {
        let pad = &self.platforms[index];
        pad.point_at(pad.from + ((pad.to - pad.from) * 0.25).min(2.))
    }

    pub fn finish(&self) -> &Platform {
        &self.platforms[self.platforms.len() - 1]
    }
}

pub static COURSES: [Course; 6] = [
    Course {
        name: "Jardines elevados",
        record_file: "jardines-v1.txt",
        description: "Practica el salto y enlaza las curvas de las terrazas.",
        difficulty: "Iniciación",
        accent: [99, 202, 151],
        platforms: &[
            pad(0., 9., -5., 7., 0., Start),
            slope([0., 0.], 6., [7., 17.], [0., 2.]),
            pad(0., 6., 17., 21., 2., Track),
            pad(0., 6., 21., 25., 2., Boost),
            pad(0.7, 12.5, 29., 43., 1.5, Checkpoint),
            slope([0.7, 3.5], 5.6, [43., 51.], [1.5, 1.5]),
            slope([3.5, -3.], 5.4, [51., 64.], [1.5, 1.5]),
            slope([-3., -3.], 5., [64., 72.], [1.5, 0.]),
            pad(-3., 8., 72., 82., 0., Finish),
        ],
        launches: &[Launch::jump(3, 4)],
        stars: &[
            vec3(0., 0.7, -4.),
            vec3(0., 2.7, -19.),
            vec3(0., 2.2, -37.5),
            vec3(3.1, 2.2, -50.),
            vec3(-2., 2.2, -62.),
        ],
    },
    Course {
        name: "Cañón de cobalto",
        record_file: "cobalto-v1.txt",
        description: "Dos saltos enlazados con una bajada y un aterrizaje a la derecha.",
        difficulty: "Intermedio",
        accent: [111, 160, 255],
        platforms: &[
            pad(0., 9., -5., 7., 0., Start),
            slope([0., -1.7], 5.6, [7., 18.], [0., 3.]),
            pad(-1.7, 5.6, 18., 23., 3., Boost),
            pad(-1.7, 9.5, 29.5, 41., 2., Checkpoint),
            slope([-1.7, 0.6], 5.2, [41., 50.], [2., -1.]),
            pad(0.6, 6., 50., 53., -1., Track),
            pad(0.6, 6., 53., 57., -1., Boost),
            pad(2.5, 9.5, 63., 76., -1.5, Checkpoint),
            slope([2.5, -1.6], 4.2, [76., 87.], [-1.5, -1.5]),
            pad(-1.6, 8., 87., 97., -1.5, Finish),
        ],
        launches: &[Launch::jump(2, 3), Launch::jump(6, 7)],
        stars: &[
            vec3(0., 0.7, -4.),
            vec3(-1.55, 3.4, -17.),
            vec3(-1.7, 2.7, -37.5),
            vec3(0.6, -0.3, -51.),
            vec3(2.5, -0.8, -70.),
            vec3(-0.5, -0.8, -84.),
        ],
    },
    Course {
        name: "Acueducto bifurcado",
        record_file: "acueducto-v1.txt",
        description: "Puente seguro a la izquierda, salto rápido a la derecha.",
        difficulty: "Iniciación",
        accent: [95, 217, 223],
        platforms: &[
            pad(0., 10., -4., 7., 0., Start),
            pad(0., 11., 7., 19., 0., Track),
            slope([-2., -5.3], 4.6, [19., 29.], [0., 0.8]),
            pad(-5.3, 4., 29., 39., 0.8, Track),
            slope([-5.3, -2.8], 4., [39., 51.], [0.8, 0.]),
            pad(2.1, 4., 19., 22., 0., Track),
            pad(2.4, 3.4, 22., 27., 0., Boost),
            pad(2.4, 4.6, 33., 51., 0., Track),
            pad(0., 12., 51., 64., 0., Checkpoint),
            slope([0., -3.], 5.8, [64., 78.], [0., 1.7]),
            pad(-7.18, 0.24, 29.3, 38.7, 1.08, Track),
            pad(-3.42, 0.24, 29.3, 38.7, 1.08, Track),
            pad(-3., 8., 78., 89., 1.7, Finish),
        ],
        launches: &[Launch::jump(6, 7)],
        stars: &[
            vec3(0., 0.7, -6.),
            vec3(0., 0.7, -12.),
            vec3(0., 0.7, -59.),
            vec3(-1.5, 1.55, -71.),
        ],
    },
    Course {
        name: "Cornisa de cristal",
        record_file: "cornisa-v1.txt",
        description: "Frena en las terrazas y cambia de apoyo entre las curvas.",
        difficulty: "Intermedio",
        accent: [181, 133, 255],
        platforms: &[
            pad(0., 9., -4., 8., 0., Start),
            slope([0., 3.8], 5.8, [8., 23.], [0., 2.8]),
            slope([3.8, -4.4], 5.3, [23., 43.], [2.8, 3.4]),
            pad(-4.4, 10., 43., 54., 3.4, Checkpoint),
            slope([-4.4, 3.3], 5., [54., 72.], [3.4, 1.]),
            slope([3.3, -1.8], 4.6, [72., 85.], [1., 1.]),
            slope([-1.8, 0.3], 5.4, [85., 96.], [1., 0.]),
            pad(0.3, 9., 96., 107., 0., Finish),
        ],
        launches: &[],
        stars: &[
            vec3(0., 0.7, -5.),
            vec3(2.8, 2.8, -19.),
            vec3(-1.95, 3.92, -37.),
            vec3(-4.4, 4.1, -49.),
            vec3(1.58, 2.23, -68.),
            vec3(0.2, 1.7, -80.),
        ],
    },
    Course {
        name: "Forja suspendida",
        record_file: "forja-v1.txt",
        description: "Déjate caer al primer rellano. Salta en el segundo corte.",
        difficulty: "Avanzado",
        accent: [238, 140, 101],
        platforms: &[
            pad(0., 10., -4., 7., 4., Start),
            slope([0., 0.], 6.5, [7., 19.], [4., 1.]),
            pad(0., 6.5, 19., 24., 1., Boost),
            pad(-1.8, 11., 27., 46., -1.5, Checkpoint),
            slope([-1.8, -4.2], 5.6, [46., 60.], [-1.5, -0.9]),
            pad(-4.2, 5.6, 60., 66., -0.9, Boost),
            pad(-3.5, 9.4, 72.5, 88., -1.8, Checkpoint),
            slope([-3.5, 0.], 5.5, [88., 100.], [-1.8, -0.4]),
            pad(0., 8., 100., 111., -0.4, Finish),
        ],
        launches: &[Launch::drop(2, 3), Launch::jump(5, 6)],
        stars: &[
            vec3(0., 4.7, -5.),
            vec3(0., 2.5, -16.),
            vec3(-1.8, -0.8, -43.),
            vec3(-3.34, -0.41, -55.),
            vec3(-3.5, -1.1, -83.),
            vec3(-1.16, -0.17, -96.),
        ],
    },
    Course {
        name: "Observatorio cenital",
        record_file: "observatorio-v1.txt",
        description: "Viaducto, salto largo y una última cornisa en ascenso.",
        difficulty: "Avanzado",
        accent: [238, 164, 221],
        platforms: &[
            pad(0., 9., -4., 7., 0., Start),
            slope([0., -4.], 5.6, [7., 22.], [0., 3.]),
            pad(-4., 8., 22., 33., 3., Checkpoint),
            slope([-4., 2.5], 4.1, [33., 52.], [3., 4.]),
            pad(2.5, 4.1, 52., 58., 4., Boost),
            pad(3.6, 9.6, 65.5, 86., 3., Checkpoint),
            slope([3.6, -3.4], 5.2, [86., 103.], [3., 1.]),
            slope([-3.4, -0.7], 3.8, [103., 116.], [1., 2.8]),
            pad(-0.7, 8., 116., 128., 2.8, Finish),
        ],
        launches: &[Launch::jump(4, 5)],
        stars: &[
            vec3(0., 0.7, -5.),
            vec3(-3.1, 3., -19.),
            vec3(-4., 3.7, -27.),
            vec3(1.1, 4.5, -48.),
            vec3(3.6, 3.7, -77.),
            vec3(-2.16, 2.05, -100.),
            vec3(-1.95, 2.53, -110.),
        ],
    },
];
