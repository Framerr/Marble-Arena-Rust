use macroquad::math::{Vec3, vec3};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Track,
    Start,
    Checkpoint,
    Boost,
    Finish,
}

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

pub struct Course {
    pub name: &'static str,
    pub description: &'static str,
    pub difficulty: &'static str,
    pub accent: [u8; 3],
    pub platforms: &'static [Platform],
    pub stars: &'static [Vec3],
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
        description: "Aprende a saltar y enlaza las curvas.",
        difficulty: "Iniciación",
        accent: [99, 202, 151],
        platforms: &[
            pad(0., 9., -5., 7., 0., Start),
            slope([0., 0.], 6., [7., 17.], [0., 2.]),
            pad(0., 6., 17., 21., 2., Track),
            pad(0., 6., 21., 25., 2., Boost),
            pad(0., 11., 30., 43., 1.5, Checkpoint),
            slope([0., 3.], 5.2, [43., 51.], [1.5, 1.5]),
            slope([3., -3.], 5.2, [51., 64.], [1.5, 1.5]),
            slope([-3., -3.], 5., [64., 72.], [1.5, 0.]),
            pad(-3., 8., 72., 82., 0., Finish),
        ],
        stars: &[
            vec3(0., 0.7, -4.),
            vec3(0., 2.7, -19.),
            vec3(0., 2.2, -37.5),
            vec3(2.6, 2.2, -50.),
            vec3(-2., 2.2, -62.),
        ],
    },
    Course {
        name: "Cañón de cobalto",
        description: "Dos saltos largos y una bajada rápida.",
        difficulty: "Intermedio",
        accent: [111, 160, 255],
        platforms: &[
            pad(0., 9., -5., 7., 0., Start),
            slope([0., 0.], 5.3, [7., 18.], [0., 3.]),
            pad(0., 5.3, 18., 23., 3., Boost),
            pad(0., 9., 29.5, 41., 2., Checkpoint),
            slope([0., 0.], 4.4, [41., 50.], [2., -1.]),
            pad(0., 5.2, 50., 53., -1., Track),
            pad(0., 5.2, 53., 57., -1., Boost),
            pad(0., 9., 63., 76., -1.5, Checkpoint),
            slope([0., 2.4], 3.6, [76., 87.], [-1.5, -1.5]),
            pad(2.4, 7., 87., 97., -1.5, Finish),
        ],
        stars: &[
            vec3(0., 0.7, -4.),
            vec3(0., 3.4, -17.),
            vec3(0., 2.7, -37.5),
            vec3(0., -0.3, -51.),
            vec3(0., -0.8, -70.),
            vec3(1.7, -0.8, -84.),
        ],
    },
    Course {
        name: "Acueducto bifurcado",
        description: "Puente seguro a la izquierda, salto rápido a la derecha.",
        difficulty: "Iniciación",
        accent: [95, 217, 223],
        platforms: &[
            pad(0., 10., -4., 7., 0., Start),
            pad(0., 11., 7., 19., 0., Track),
            slope([-2., -5.3], 4., [19., 29.], [0., 0.]),
            pad(-5.3, 3.6, 29., 39., 0., Track),
            slope([-5.3, -2.8], 3.6, [39., 51.], [0., 0.]),
            pad(2.1, 4., 19., 22., 0., Track),
            pad(2.4, 3.4, 22., 27., 0., Boost),
            pad(2.4, 4.6, 33., 51., 0., Track),
            pad(0., 12., 51., 64., 0., Checkpoint),
            slope([0., 0.], 5.5, [64., 76.], [0., 1.7]),
            pad(0., 8., 76., 87., 1.7, Finish),
        ],
        stars: &[
            vec3(0., 0.7, -6.),
            vec3(0., 0.7, -12.),
            vec3(0., 0.7, -59.),
            vec3(0., 1.7, -71.),
        ],
    },
    Course {
        name: "Cornisa de cristal",
        description: "Encadena curvas y ajusta la velocidad en la cornisa.",
        difficulty: "Intermedio",
        accent: [181, 133, 255],
        platforms: &[
            pad(0., 9., -4., 8., 0., Start),
            slope([0., 3.8], 5.8, [8., 23.], [0., 2.8]),
            slope([3.8, -3.5], 5., [23., 43.], [2.8, 2.8]),
            pad(-3.5, 8., 43., 54., 2.8, Checkpoint),
            slope([-3.5, 3.], 5., [54., 72.], [2.8, 1.]),
            slope([3., -1.5], 4.1, [72., 85.], [1., 1.]),
            slope([-1.5, -1.5], 5., [85., 94.], [1., 0.]),
            pad(-1.5, 8.5, 94., 105., 0., Finish),
        ],
        stars: &[
            vec3(0., 0.7, -5.),
            vec3(2.8, 2.8, -19.),
            vec3(-1.3, 3.5, -37.),
            vec3(-3.5, 3.5, -49.),
            vec3(1.6, 2.1, -68.),
            vec3(0.2, 1.7, -80.),
        ],
    },
    Course {
        name: "Forja suspendida",
        description: "Déjate caer al primer rellano. Salta en el segundo corte.",
        difficulty: "Avanzado",
        accent: [238, 140, 101],
        platforms: &[
            pad(0., 10., -4., 7., 4., Start),
            slope([0., 0.], 6.5, [7., 19.], [4., 1.]),
            pad(0., 6.5, 19., 24., 1., Boost),
            pad(0., 10., 27.5, 46., -1.5, Checkpoint),
            slope([0., -3.], 5.6, [46., 60.], [-1.5, -1.5]),
            pad(-3., 5.6, 60., 66., -1.5, Boost),
            pad(-3., 8., 72.5, 88., -1.8, Checkpoint),
            slope([-3., 0.], 5.5, [88., 99.], [-1.8, -0.4]),
            pad(0., 8., 99., 110., -0.4, Finish),
        ],
        stars: &[
            vec3(0., 4.7, -5.),
            vec3(0., 2.5, -16.),
            vec3(0., -0.8, -43.),
            vec3(-2., -0.8, -55.),
            vec3(-3., -1.1, -83.),
            vec3(-0.7, -0.1, -96.),
        ],
    },
    Course {
        name: "Observatorio cenital",
        description: "Sube por el viaducto y domina el salto más largo.",
        difficulty: "Avanzado",
        accent: [238, 164, 221],
        platforms: &[
            pad(0., 9., -4., 7., 0., Start),
            slope([0., -4.], 5.6, [7., 22.], [0., 3.]),
            pad(-4., 8., 22., 33., 3., Checkpoint),
            slope([-4., 2.5], 4.1, [33., 52.], [3., 4.]),
            pad(2.5, 4.1, 52., 58., 4., Boost),
            pad(2.5, 8., 65.5, 86., 3., Checkpoint),
            slope([2.5, -2.], 4.6, [86., 103.], [3., 1.]),
            pad(-2., 3.2, 103., 113., 1., Track),
            pad(-2., 8., 113., 124., 1., Finish),
        ],
        stars: &[
            vec3(0., 0.7, -5.),
            vec3(-3.1, 3., -19.),
            vec3(-4., 3.7, -27.),
            vec3(1.1, 4.5, -48.),
            vec3(2.5, 3.7, -77.),
            vec3(-1.2, 2.0, -100.),
            vec3(-2., 1.7, -109.),
        ],
    },
];
