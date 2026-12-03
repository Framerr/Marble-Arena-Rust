use crate::game::{Course, MAX_PLAYERS, RADIUS, Racer, Surface};
use macroquad::prelude::*;
use std::{f32::consts::TAU, thread_local};

thread_local! {
    static UI_FONT: Font = {
        let mut font = load_ttf_font_from_bytes(include_bytes!("../assets/Barlow-Medium.ttf"))
            .expect("embedded Barlow font");
        font.set_filter(FilterMode::Linear);
        font
    };
}

pub const INK: Color = Color::from_rgba(11, 18, 30, 255);
pub const PANEL: Color = Color::from_rgba(20, 32, 48, 245);
pub const TEXT: Color = Color::from_rgba(232, 241, 252, 255);
pub const MUTED: Color = Color::from_rgba(156, 175, 193, 255);
pub const MINT: Color = Color::from_rgba(103, 241, 200, 255);
const GOLD: Color = Color::from_rgba(255, 202, 91, 255);

const PALETTE: [Color; MAX_PLAYERS] = [
    MINT,
    Color::from_rgba(255, 143, 125, 255),
    Color::from_rgba(133, 186, 255, 255),
    Color::from_rgba(249, 167, 224, 255),
    GOLD,
    Color::from_rgba(185, 164, 255, 255),
    Color::from_rgba(218, 249, 124, 255),
    Color::from_rgba(100, 226, 249, 255),
];

fn racer_color(id: u8) -> Color {
    PALETTE[usize::from(id) - 1]
}

struct MarbleView {
    position: Vec3,
    rolling: Quat,
    respawns: u16,
}

pub struct Scene {
    platforms: Mesh,
    marbles: [Option<MarbleView>; MAX_PLAYERS],
    focus: Vec3,
    camera_respawns: Option<u16>,
    camera_offset: f32,
}

impl Scene {
    pub fn new(course: &Course, index: usize, camera_offset: f32) -> Self {
        let mut mesh = Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            texture: None,
        };
        for pad in course.platforms {
            let top = match (pad.kind, index) {
                (Surface::Start | Surface::Finish, _) => Color::from_rgba(41, 106, 104, 255),
                (Surface::Boost, _) => Color::from_rgba(139, 77, 45, 255),
                (Surface::Checkpoint, _) => Color::from_rgba(45, 100, 133, 255),
                (_, 0) => Color::from_rgba(55, 75, 98, 255),
                _ => Color::from_rgba(57, 64, 117, 255),
            };
            let point = |x, distance, offset| vec3(x, pad.height(distance) + offset, -distance);
            let left = pad.x - pad.half;
            let right = pad.x + pad.half;
            let [a, b, c, d] = [
                point(left, pad.from, 0.),
                point(right, pad.from, 0.),
                point(right, pad.to, 0.),
                point(left, pad.to, 0.),
            ];
            let depth = Vec3::Y * 0.72;
            quad(&mut mesh, [a, b, c, d], top);
            for (p, q, shade) in [(a, b, 0.62), (b, c, 0.47), (c, d, 0.62), (d, a, 0.37)] {
                quad(&mut mesh, [p, q, q - depth, p - depth], tint(top, shade));
            }
            let edge = match pad.kind {
                Surface::Boost => GOLD,
                Surface::Start | Surface::Checkpoint | Surface::Finish => MINT,
                _ => tint(top, 1.65),
            };
            for x in [left + 0.08, right - 0.20] {
                quad(
                    &mut mesh,
                    [
                        point(x, pad.from, 0.014),
                        point(x + 0.12, pad.from, 0.014),
                        point(x + 0.12, pad.to, 0.014),
                        point(x, pad.to, 0.014),
                    ],
                    edge,
                );
            }
            let mut distance = pad.from + 0.55;
            while distance < pad.to - 0.3 {
                if pad.kind == Surface::Boost {
                    for side in [-1., 1.] {
                        quad(
                            &mut mesh,
                            [
                                point(pad.x, distance + 0.45, 0.021),
                                point(pad.x + side * pad.half * 0.69, distance, 0.021),
                                point(pad.x + side * pad.half * 0.69, distance + 0.19, 0.021),
                                point(pad.x, distance + 0.64, 0.021),
                            ],
                            edge,
                        );
                    }
                } else {
                    quad(
                        &mut mesh,
                        [
                            point(left + 0.21, distance, 0.012),
                            point(right - 0.21, distance, 0.012),
                            point(right - 0.21, distance + 0.025, 0.012),
                            point(left + 0.21, distance + 0.025, 0.012),
                        ],
                        tint(top, 0.77),
                    );
                }
                distance += if pad.kind == Surface::Boost { 0.95 } else { 2. };
            }
            if pad.kind == Surface::Finish {
                for row in 0..2 {
                    for col in 0..12 {
                        let x = left + col as f32 * pad.half / 6.;
                        let s = pad.from + 0.9 + row as f32 * 0.42;
                        quad(
                            &mut mesh,
                            [
                                point(x, s, 0.025),
                                point(x + pad.half / 6., s, 0.025),
                                point(x + pad.half / 6., s + 0.42, 0.025),
                                point(x, s + 0.42, 0.025),
                            ],
                            if (row + col) % 2 == 0 { MINT } else { INK },
                        );
                    }
                }
            }
        }
        Self {
            platforms: mesh,
            marbles: std::array::from_fn(|_| None),
            focus: Vec3::ZERO,
            camera_respawns: None,
            camera_offset,
        }
    }

    pub fn draw(&mut self, course: &Course, racers: &[Racer], local: Racer, dt: f32, sync: bool) {
        let t = get_time() as f32;
        let follow = 1. - (-12. * dt).exp();
        let camera_target = vec3(
            local.position.x * 0.77 + self.camera_offset,
            local.position.y.max(-2.),
            local.position.z,
        );
        if self.camera_respawns != Some(local.respawns) {
            self.focus = camera_target;
            self.camera_respawns = Some(local.respawns);
        }
        self.focus = self.focus.lerp(camera_target, follow);

        backdrop();
        set_camera(&Camera3D {
            position: self.focus + vec3(0., 6.1, 8.6),
            target: self.focus + vec3(0., -0.5, -4.8),
            up: Vec3::Y,
            fovy: 52.,
            z_far: 190.,
            ..Default::default()
        });
        draw_plane(
            vec3(0., -13., -42.),
            vec2(155., 155.),
            None,
            Color::from_rgba(20, 32, 52, 255),
        );
        for n in 0..22 {
            let z = 10. - n as f32 * 6.;
            let x = 11. + (n % 4) as f32 * 3.7;
            let height = 3.7 + (n * 17 % 7) as f32 * 0.85;
            for x in [x, -x - 3.] {
                draw_cube(
                    vec3(x, -13. + height * 0.5, z),
                    vec3(3.2, height, 3.2),
                    None,
                    Color::from_rgba(31, 48, 71, 255),
                );
                draw_cube_wires(
                    vec3(x, -13. + height * 0.5, z),
                    vec3(3.2, height, 3.2),
                    Color::from_rgba(43, 62, 83, 255),
                );
            }
            draw_line_3d(
                vec3(-60., -12.98, z),
                vec3(60., -12.98, z),
                Color::from_rgba(29, 45, 64, 255),
            );
        }
        draw_mesh(&self.platforms);
        for (index, star) in course.stars.iter().enumerate() {
            if local.stars & (1 << index) == 0 {
                draw_star(
                    *star + Vec3::Y * ((t * 3. + index as f32).sin() * 0.12 + 0.12),
                    t * 1.8,
                );
            }
        }
        let mut present = [false; MAX_PLAYERS];
        for racer in racers {
            let index = usize::from(racer.id) - 1;
            present[index] = true;
            let marble = self.marbles[index].get_or_insert(MarbleView {
                position: racer.position,
                rolling: Quat::IDENTITY,
                respawns: racer.respawns,
            });
            if racer.respawns != marble.respawns
                || racer.position.distance_squared(marble.position) > 25.
            {
                marble.position = racer.position;
                marble.respawns = racer.respawns;
                marble.rolling = Quat::IDENTITY;
            }
            let next = if sync || racer.id != local.id {
                marble.position.lerp(racer.position, 1. - (-22. * dt).exp())
            } else {
                racer.position
            };
            let mut movement = next - marble.position;
            movement.y = 0.;
            if movement.length_squared() > 0.000001 {
                let axis = Vec3::Y.cross(movement).normalize();
                marble.rolling =
                    Quat::from_axis_angle(axis, movement.length() / RADIUS) * marble.rolling;
            }
            marble.position = next;
            for pad in course.platforms {
                let distance = -next.z;
                let top = pad.height(distance);
                if (next.x - pad.x).abs() <= pad.half - 0.33
                    && (pad.from..=pad.to).contains(&distance)
                    && next.y >= top
                    && next.y - top < 4.
                {
                    let mut shadow = Mesh {
                        vertices: Vec::new(),
                        indices: Vec::new(),
                        texture: None,
                    };
                    let center = vec3(next.x, top + 0.036, next.z);
                    for i in 0..16 {
                        let edge = |i| {
                            let angle = i as f32 / 16. * TAU;
                            let offset = angle.sin() * 0.38;
                            vec3(
                                center.x + angle.cos() * 0.38,
                                pad.height(distance - offset) + 0.034,
                                center.z + offset,
                            )
                        };
                        triangle(
                            &mut shadow,
                            [center, edge(i), edge(i + 1)],
                            Color::new(0.035, 0.061, 0.10, 0.54),
                        );
                    }
                    draw_mesh(&shadow);
                    break;
                }
            }
            draw_marble(marble, racer_color(racer.id));
        }
        for (index, exists) in present.into_iter().enumerate() {
            if !exists {
                self.marbles[index] = None;
            }
        }
        set_default_camera();
    }
}

fn tint(color: Color, strength: f32) -> Color {
    Color::new(
        (color.r * strength).min(1.),
        (color.g * strength).min(1.),
        (color.b * strength).min(1.),
        color.a,
    )
}

fn vertex(point: Vec3, color: Color) -> Vertex {
    Vertex::new(point.x, point.y, point.z, 0., 0., color)
}

fn quad(mesh: &mut Mesh, points: [Vec3; 4], color: Color) {
    let n = mesh.vertices.len() as u16;
    mesh.vertices
        .extend(points.map(|point| vertex(point, color)));
    mesh.indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
}

fn triangle(mesh: &mut Mesh, points: [Vec3; 3], color: Color) {
    let n = mesh.vertices.len() as u16;
    mesh.vertices
        .extend(points.map(|point| vertex(point, color)));
    mesh.indices.extend([n, n + 1, n + 2]);
}

fn draw_star(center: Vec3, angle: f32) {
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: None,
    };
    let rotation = Quat::from_rotation_y(angle);
    let point = |index: i32| {
        let theta = index as f32 * TAU / 10. + TAU / 4.;
        let radius = if index % 2 == 0 { 0.43 } else { 0.19 };
        center + rotation * vec3(theta.cos() * radius, theta.sin() * radius, 0.)
    };
    for i in 0..10 {
        let shade = if i % 2 == 0 { GOLD } else { tint(GOLD, 0.78) };
        let face = rotation * Vec3::Z * 0.095;
        triangle(&mut mesh, [center + face, point(i), point(i + 1)], shade);
        triangle(&mut mesh, [center - face, point(i + 1), point(i)], shade);
    }
    draw_mesh(&mesh);
}

fn draw_marble(marble: &MarbleView, color: Color) {
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: None,
    };
    let light = vec3(-0.4, 0.85, 0.48).normalize();
    const SIDES: u16 = 20;
    const ROWS: u16 = 14;
    for row in 0..=ROWS {
        let theta = f32::from(row) * (TAU * 0.5) / f32::from(ROWS);
        for col in 0..=SIDES {
            let phi = f32::from(col) * TAU / f32::from(SIDES);
            let normal = marble.rolling
                * vec3(
                    theta.sin() * phi.cos(),
                    theta.cos(),
                    theta.sin() * phi.sin(),
                );
            let shade = if (6..=8).contains(&row) { 0.52 } else { 1. };
            let diffuse = 0.42 + 0.66 * normal.dot(light).max(0.);
            let gloss = normal
                .dot(vec3(-0.36, 0.68, 0.64).normalize())
                .max(0.)
                .powi(19)
                * 0.9;
            let mut color = tint(color, diffuse * shade);
            color.r += (1. - color.r) * gloss;
            color.g += (1. - color.g) * gloss;
            color.b += (1. - color.b) * gloss;
            mesh.vertices
                .push(vertex(marble.position + normal * RADIUS, color));
            if row < ROWS && col < SIDES {
                let i = row * (SIDES + 1) + col;
                let next = i + SIDES + 1;
                mesh.indices.extend([i, next, i + 1, i + 1, next, next + 1]);
            }
        }
    }
    draw_mesh(&mesh);
}

pub fn backdrop() {
    clear_background(INK);
    for line in 0..24 {
        let y = line as f32 * screen_height() / 24.;
        draw_rectangle(
            0.,
            y,
            screen_width(),
            screen_height() / 24. + 1.,
            Color::new(
                0.043 + line as f32 * 0.002,
                0.075 + line as f32 * 0.003,
                0.13 + line as f32 * 0.004,
                1.,
            ),
        );
    }
}

pub fn time_label(ticks: u32) -> String {
    let millis = u64::from(ticks) * 1000 / u64::from(crate::game::HZ);
    format!(
        "{:02}:{:02}.{:03}",
        millis / 60_000,
        millis / 1000 % 60,
        millis % 1000
    )
}

pub fn text(value: impl AsRef<str>, x: f32, baseline: f32, size: f32, color: Color) {
    UI_FONT.with(|font| {
        draw_text_ex(
            value,
            x,
            baseline,
            TextParams {
                font: Some(font),
                font_size: size.ceil() as u16,
                font_scale: size / size.ceil(),
                color,
                ..Default::default()
            },
        );
    });
}

fn text_width(value: &str, size: f32) -> f32 {
    UI_FONT
        .with(|font| measure_text(value, Some(font), size.ceil() as u16, size / size.ceil()).width)
}

pub fn fitted_text(value: &str, x: f32, baseline: f32, size: f32, width: f32, color: Color) {
    let measured = text_width(value, size);
    text(
        value,
        x,
        baseline,
        size * (width / measured.max(1.)).min(1.),
        color,
    );
}

pub fn hud(course: &Course, local: Racer, racers: &[Racer], mode: &str) {
    let width = screen_width();
    let left = (width * 0.47).clamp(200., 330.);
    let side = (width * 0.36).clamp(165., 235.);
    draw_rectangle(16., 16., left, 102., PANEL);
    draw_rectangle(16., 16., 3., 102., MINT);
    fitted_text(course.name, 32., 48., 26., left - 32., TEXT);
    text(time_label(local.ticks), 32., 80., 28., MINT);
    text(
        format!(
            "Estrellas  {} / {}",
            local.stars.count_ones(),
            course.stars.len()
        ),
        32.,
        104.,
        18.,
        GOLD,
    );

    let right = width - side - 16.;
    draw_rectangle(right, 16., side, 46. + 25. * racers.len() as f32, PANEL);
    fitted_text(mode, right + 13., 44., 18., side - 26., MUTED);
    let mut order = racers.to_vec();
    order.sort_by_key(|racer| {
        (
            !racer.finished,
            if racer.finished { racer.ticks } else { 0 },
            racer.id,
        )
    });
    for (index, racer) in order.iter().enumerate() {
        let y = 68. + index as f32 * 25.;
        draw_circle(right + 17., y - 5., 4., racer_color(racer.id));
        let label = if racer.id == local.id {
            "Tú".to_owned()
        } else {
            format!("Canica {}", racer.id)
        };
        text(&label, right + 29., y, 17., TEXT);
        let score = if racer.finished {
            time_label(racer.ticks)
        } else {
            format!("{}/{}", racer.stars.count_ones(), course.stars.len())
        };
        let score_width = text_width(&score, 17.);
        text(&score, right + side - 11. - score_width, y, 17., MUTED);
    }

    let y = screen_height() - 48.;
    draw_rectangle(16., y, width - 32., 32., PANEL);
    fitted_text(
        "WASD o flechas · Espacio para saltar · Mayús para frenar · R para volver · Mayús + R para reiniciar · Esc para salir",
        28.,
        y + 22.,
        18.,
        width - 57.,
        TEXT,
    );

    if !local.finished
        && let Some(finish) = course.platforms.last()
        && (-local.position.z >= finish.from && -local.position.z <= finish.to)
        && (local.position.x - finish.x).abs() <= finish.half
        && (local.position.y - finish.high).abs() < 2.
    {
        let missing = course
            .stars
            .len()
            .saturating_sub(local.stars.count_ones() as usize);
        if missing > 0 {
            let label = if missing == 1 {
                "Te falta 1 estrella".to_owned()
            } else {
                format!("Te faltan {missing} estrellas")
            };
            let panel_width = text_width(&label, 21.) + 32.;
            let x = (width - panel_width) / 2.;
            draw_rectangle(x, y - 46., panel_width, 36., PANEL);
            text(&label, x + 16., y - 22., 21., GOLD);
        }
    }

    if local.finished {
        let panel_width = width.min(560.) - 48.;
        let x = (width - panel_width) / 2.;
        let y = screen_height() * 0.43;
        draw_rectangle(x, y, panel_width, 126., PANEL);
        draw_rectangle(x, y, panel_width, 3., MINT);
        text("Meta alcanzada", x + 24., y + 40., 29., TEXT);
        text(time_label(local.ticks), x + 24., y + 76., 31., MINT);
        text("Pulsa R para otra vuelta", x + 24., y + 107., 19., MUTED);
    }
}
