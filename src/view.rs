use crate::{
    camera::{CameraMode, CameraRig},
    course::{Course, LaunchAction, Platform, Surface},
    game::{FALL_EFFECT, MAX_PLAYERS, RESET_EFFECT, Racer},
    physics::{RADIUS, support_height},
};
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
    pub camera: CameraRig,
    spectator_camera: CameraRig,
    watched: Option<u8>,
    feedback: crate::feedback::Feedback,
    pub reduced: bool,
    pub ghost: Option<Vec3>,
    pub star_guide: bool,
}

impl Scene {
    pub fn new(course: &Course, camera_offset: f32) -> Self {
        Self {
            platforms: build_track(course),
            marbles: std::array::from_fn(|_| None),
            camera: CameraRig::new(camera_offset),
            spectator_camera: CameraRig::new(0.),
            watched: None,
            feedback: crate::feedback::Feedback::default(),
            reduced: false,
            ghost: None,
            star_guide: false,
        }
    }

    pub fn change_course(&mut self, course: &Course) {
        self.platforms = build_track(course);
        self.marbles.fill_with(|| None);
        self.camera.reset_follow();
        self.spectator_camera.reset_follow();
        self.watched = None;
        self.feedback = crate::feedback::Feedback::default();
    }

    pub fn star_pulse(&self) -> f32 {
        if self.reduced {
            0.
        } else {
            self.feedback.star_pulse
        }
    }

    pub fn draw(
        &mut self,
        course: &Course,
        racers: &[Racer],
        local: Racer,
        dt: f32,
        sync: bool,
        watch: Option<Racer>,
    ) {
        let t = get_time() as f32;
        let camera = if let Some(target) = watch {
            if self.watched != Some(target.id) {
                self.spectator_camera.reset_follow();
            }
            self.spectator_camera.mirror(target.camera);
            self.spectator_camera.follow(target, dt)
        } else {
            if self.watched.is_some() {
                self.camera.reset_follow();
            }
            self.camera.follow(local, dt)
        };
        self.watched = watch.map(|racer| racer.id);
        let point_of_view = watch.unwrap_or(local);
        backdrop();
        set_camera(&camera);
        draw_environment(course);
        draw_mesh(&self.platforms);
        draw_landing_gates(course);
        if !self.reduced {
            let mut arrows = Mesh {
                vertices: Vec::new(),
                indices: Vec::new(),
                texture: None,
            };
            for pad in course
                .platforms
                .iter()
                .filter(|pad| pad.kind == Surface::Boost)
            {
                let mut distance = pad.from + (t * 3.).rem_euclid(1.0);
                while distance + 0.7 < pad.to {
                    chevron(&mut arrows, pad, 0., distance, pad.half * 0.35, GOLD);
                    distance += 1.;
                }
            }
            for vertex in &mut arrows.vertices {
                vertex.position.y += 0.016;
            }
            draw_mesh(&arrows);
        }
        self.feedback
            .draw(point_of_view, course.stars, dt, self.reduced);
        for (index, star) in course.stars.iter().enumerate() {
            if point_of_view.stars & (1 << index) == 0 {
                draw_star(
                    *star
                        + Vec3::Y
                            * if self.reduced {
                                0.12
                            } else {
                                (t * 3. + index as f32).sin() * 0.12 + 0.12
                            },
                    if self.reduced { 0. } else { t * 1.8 },
                );
            }
        }
        if self.star_guide && !local.retired() {
            draw_star_guide(course, local);
        }
        if let Some(ghost) = self.ghost {
            draw_sphere(
                ghost,
                RADIUS * 0.93,
                None,
                Color::from_rgba(164, 242, 255, 74),
            );
            draw_sphere_wires(ghost, RADIUS, None, Color::from_rgba(164, 242, 255, 132));
        }
        let mut present = [false; MAX_PLAYERS];
        for racer in racers.iter().filter(|racer| !racer.eliminated()) {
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
                smooth_position(course, marble.position, racer.position, dt)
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
            draw_shadow(course, next);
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

fn draw_shadow(course: &Course, next: Vec3) {
    for pad in course.platforms {
        let distance = -next.z;
        let top = pad.height(distance);
        if pad.contains(next, -0.33) && next.y >= top && next.y - top < 4. {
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
}

fn smooth_position(course: &Course, previous: Vec3, target: Vec3, dt: f32) -> Vec3 {
    let mut position = previous.lerp(target, 1. - (-22. * dt).exp());
    let grounded = course.platforms.iter().any(|pad| {
        pad.contains(target, 0.12) && (target.y - support_height(pad, -target.z)).abs() < 0.015
    });
    if grounded {
        for pad in course.platforms {
            if pad.contains(position, 0.12) {
                let top = support_height(pad, -position.z);
                if top <= target.y + 0.65 && top - position.y <= 0.65 {
                    position.y = position.y.max(top);
                }
            }
        }
    }
    position
}

fn track_color(course: &Course) -> Color {
    let [red, green, blue] = course.accent;
    Color::from_rgba(red, green, blue, 255)
}

fn draw_landing_gates(course: &Course) {
    for launch in course.launches {
        let pad = &course.platforms[launch.landing];
        let center = pad.point_at(pad.from + 1.15);
        let color = match launch.action {
            LaunchAction::Jump => GOLD,
            LaunchAction::Drop => MINT,
        };
        let width = pad.half * 2.;
        for side in [-1., 1.] {
            let at = center + vec3(side * (pad.half + 0.13), 0.7, 0.);
            draw_cube(at, vec3(0.26, 1.4, 0.28), None, mix(INK, color, 0.55));
            draw_cube(at + Vec3::Y * 0.68, vec3(0.34, 0.17, 0.37), None, color);
        }
        let edge = center + vec3(0., 0.026, -0.02);
        draw_cube(edge, vec3(width, 0.025, 0.13), None, mix(INK, color, 0.72));
    }
}

fn draw_environment(course: &Course) {
    let accent = track_color(course);
    let base = Color::from_rgba(16, 24, 39, 255);
    let fog = mix(base, accent, 0.08);
    let column = mix(base, accent, 0.14);
    let trim = mix(base, accent, 0.22);
    draw_plane(vec3(0., -13., -55.), vec2(155., 190.), None, fog);
    if course.name == "Jardines elevados" {
        for row in 0..10 {
            let z = 2. - row as f32 * 9.;
            for side in [-1., 1.] {
                let x = side * (13. + (row % 3) as f32);
                draw_cube(vec3(x, -10., z), vec3(7., 4., 7.), None, column);
                draw_cube(vec3(x, -7.8, z), vec3(7., 0.4, 7.), None, trim);
                draw_cube(vec3(x, -6.3, z), vec3(0.7, 3.2, 0.7), None, column);
                draw_sphere(vec3(x, -4.4, z), 2.3, None, mix(column, accent, 0.27));
            }
        }
        return;
    }
    if course.name == "Observatorio cenital" {
        for row in 0..7 {
            let z = -8. - row as f32 * 15.;
            let x = if row % 2 == 0 { 14. } else { -16. };
            draw_cube(vec3(x, -7.5, z), vec3(4., 10., 4.), None, column);
            draw_sphere(vec3(x, -1.5, z), 3.3, None, trim);
            draw_sphere_wires(vec3(x, -1.5, z), 3.4, None, mix(trim, accent, 0.36));
        }
        return;
    }
    if course.name == "Acueducto bifurcado" {
        for pad in &course.platforms[2..5] {
            let mut distance = pad.from + 0.8;
            while distance < pad.to - 0.2 {
                let at = pad.point_at(distance);
                for side in [-1., 1.] {
                    // Exterior stone buttresses follow the bridge edge below the playable surface.
                    draw_cube(
                        at + vec3(side * (pad.half - 0.15), -0.65, 0.),
                        vec3(0.55, 1.1, 0.48),
                        None,
                        trim,
                    );
                }
                distance += 1.45;
            }
        }
    }
    for n in 0..25 {
        let z = 10. - n as f32 * 6.;
        let x = 12. + (n % 4) as f32 * 3.7;
        let height = 3.7 + (n * 17 % 7) as f32 * 0.85;
        for x in [x, -x - 3.] {
            let at = vec3(x, -13. + height * 0.5, z);
            let size = vec3(3.2, height, 3.2);
            draw_cube(at, size, None, column);
            draw_cube_wires(at, size, trim);
        }
        draw_line_3d(vec3(-60., -12.98, z), vec3(60., -12.98, z), column);
    }
}

fn mix(base: Color, other: Color, factor: f32) -> Color {
    let start = vec3(base.r, base.g, base.b);
    let end = vec3(other.r, other.g, other.b);
    let result = start.lerp(end, factor);
    Color::new(result.x, result.y, result.z, 1.)
}

fn build_track(course: &Course) -> Mesh {
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: None,
    };
    let accent = track_color(course);
    for (index, pad) in course.platforms.iter().enumerate() {
        let landing = course.name == "Acueducto bifurcado"
            && course.launches.iter().any(|launch| launch.landing == index);
        let top = match pad.kind {
            Surface::Start | Surface::Finish => mix(INK, accent, 0.51),
            Surface::Boost => Color::from_rgba(139, 77, 45, 255),
            Surface::Checkpoint => mix(INK, accent, 0.65),
            Surface::Track
                if course.name == "Acueducto bifurcado"
                    && pad.from >= 19.
                    && pad.to <= 51.
                    && pad.center_x(pad.from) < 0. =>
            {
                Color::from_rgba(87, 94, 97, 255)
            }
            Surface::Track => mix(INK, accent, 0.38),
        };
        let left = -pad.half;
        let right = pad.half;
        let [a, b, c, d, e, f, g, h] = pad.corners();
        quad(&mut mesh, [a, b, c, d], top);
        quad(&mut mesh, [h, g, f, e], tint(top, 0.34));
        let landing_mark = Color::from_rgba(212, 249, 246, 255);
        let near_face = if landing {
            mix(top, landing_mark, 0.62)
        } else {
            tint(top, 0.62)
        };
        quad(&mut mesh, [b, a, e, f], near_face);
        for (face, shade) in [
            ([c, b, f, g], 0.47),
            ([d, c, g, h], 0.62),
            ([a, d, h, e], 0.37),
        ] {
            quad(&mut mesh, face, tint(top, shade));
        }
        let edge = match pad.kind {
            Surface::Boost => GOLD,
            Surface::Start | Surface::Checkpoint | Surface::Finish => accent,
            Surface::Track => mix(top, accent, 0.54),
        };
        for x in [left + 0.08, right - 0.20] {
            surface_rect(
                &mut mesh,
                pad,
                [x, x + 0.12],
                [pad.from, pad.to],
                0.014,
                edge,
            );
        }
        let mut distance = pad.from + 0.55;
        while distance + 0.70 < pad.to {
            if pad.kind == Surface::Boost {
                chevron(&mut mesh, pad, 0., distance, pad.half * 0.69, edge);
                distance += 0.95;
            } else {
                surface_rect(
                    &mut mesh,
                    pad,
                    [left + 0.21, right - 0.21],
                    [distance, distance + 0.025],
                    0.012,
                    tint(top, 0.77),
                );
                distance += 2.;
            }
        }
        if landing {
            surface_rect(
                &mut mesh,
                pad,
                [left, right],
                [pad.from, pad.from + 0.28],
                0.025,
                landing_mark,
            );
            let tile = pad.half / 3.;
            for row in 0..2 {
                let start = pad.from + 0.38 + row as f32 * 0.48;
                for col in 0..6 {
                    if (row + col) % 2 == 0 {
                        let x = left + col as f32 * tile;
                        surface_rect(
                            &mut mesh,
                            pad,
                            [x, x + tile],
                            [start, start + 0.48],
                            0.025,
                            landing_mark,
                        );
                    }
                }
            }
        }
        match pad.kind {
            Surface::Boost => {
                let at = pad.to - 0.12;
                let block = (right - left) / 10.;
                for index in (0..10).step_by(2) {
                    let x = left + index as f32 * block;
                    surface_rect(&mut mesh, pad, [x, x + block], [at - 0.14, at], 0.024, edge);
                }
            }
            Surface::Checkpoint => {
                for s in [pad.from + 0.45, pad.from + 0.86] {
                    surface_rect(
                        &mut mesh,
                        pad,
                        [left + 0.21, right - 0.21],
                        [s, s + 0.14],
                        0.021,
                        accent,
                    );
                }
            }
            Surface::Finish => {
                let tile = pad.half / 6.;
                for row in 0..2 {
                    let s = pad.from + 0.9 + row as f32 * 0.42;
                    for col in 0..12 {
                        let x = left + col as f32 * tile;
                        let color = if (row + col) % 2 == 0 { accent } else { INK };
                        surface_rect(&mut mesh, pad, [x, x + tile], [s, s + 0.42], 0.025, color);
                    }
                }
            }
            Surface::Track | Surface::Start => {
                let destinations = || {
                    course.platforms.iter().filter(|next| {
                        next.from == pad.to && pad.contains(next.point_at(next.from), 0.)
                    })
                };
                if destinations().count() > 1 {
                    for next in destinations() {
                        let offset = next.center_x(next.from) - pad.center_x(pad.to);
                        for distance in [pad.to - 3.7, pad.to - 2.45, pad.to - 1.2] {
                            if distance >= pad.from {
                                let color = if course.name == "Acueducto bifurcado" && offset > 0. {
                                    GOLD
                                } else {
                                    accent
                                };
                                chevron(&mut mesh, pad, offset, distance, 0.58, color);
                            }
                        }
                    }
                }
            }
        }
    }
    mesh
}

fn surface_point(pad: &Platform, offset: f32, distance: f32, height: f32) -> Vec3 {
    pad.point_at(distance) + vec3(offset, height, 0.)
}

fn surface_rect(
    mesh: &mut Mesh,
    pad: &Platform,
    [left, right]: [f32; 2],
    [near, far]: [f32; 2],
    height: f32,
    color: Color,
) {
    quad(
        mesh,
        [
            surface_point(pad, left, near, height),
            surface_point(pad, right, near, height),
            surface_point(pad, right, far, height),
            surface_point(pad, left, far, height),
        ],
        color,
    );
}

fn chevron(mesh: &mut Mesh, pad: &Platform, x: f32, distance: f32, half_width: f32, color: Color) {
    let point = |offset, along| surface_point(pad, x + offset, distance + along, 0.021);
    for side in [-1., 1.] {
        let edge = side * half_width;
        quad(
            mesh,
            [
                point(0., 0.45),
                point(edge, 0.),
                point(edge, 0.19),
                point(0., 0.64),
            ],
            color,
        );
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

pub fn solo_finish(ticks: u32, comparison: Option<&str>, celebration: Option<f32>) -> bool {
    let width = (screen_width() - 32.).clamp(0., 310.);
    let x = (screen_width() - width) / 2.;
    let y = (screen_height() - 134.) / 2.;
    draw_rectangle(x, y, width, 134., PANEL);
    if let Some(alpha) = celebration {
        draw_rectangle_lines(x, y, width, 134., 2., Color { a: alpha, ..MINT });
    }
    draw_rectangle(x, y, width, 3., MINT);
    fitted_text(&time_label(ticks), x + 16., y + 34., 27., width - 32., MINT);
    if let Some(comparison) = comparison {
        fitted_text(comparison, x + 16., y + 62., 18., width - 32., TEXT);
    }
    crate::menu::button(
        Rect::new(x + 16., y + 78., (width - 32.).max(0.), 40.),
        "Reintentar · R",
        true,
        Vec2::from(mouse_position()),
        is_mouse_button_pressed(MouseButton::Left),
    )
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
    if width <= 0. || size <= 0. {
        return;
    }
    let measured = text_width(value, size);
    text(
        value,
        x,
        baseline,
        size * (width / measured.max(1.)).min(1.),
        color,
    );
}

fn nearest_pending_star(course: &Course, local: Racer) -> Option<(usize, Vec3)> {
    course
        .stars
        .iter()
        .copied()
        .enumerate()
        .filter(|(index, _)| local.stars & (1 << index) == 0)
        .min_by(|(_, a), (_, b)| {
            a.distance_squared(local.position)
                .total_cmp(&b.distance_squared(local.position))
        })
}

fn draw_star_guide(course: &Course, local: Racer) {
    let Some((_, target)) = nearest_pending_star(course, local) else {
        return;
    };
    let origin = local.position + Vec3::Y * 1.55;
    let direction = (target - origin).normalize_or_zero();
    let axis = if direction.y.abs() > 0.9 {
        Vec3::X
    } else {
        Vec3::Y
    };
    let side = direction.cross(axis).normalize_or_zero();
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: None,
    };
    let shoulder = origin + direction * 0.57;
    let tip = origin + direction * 1.2;
    for blade in [side, direction.cross(side)] {
        let edge = blade * 0.33;
        let width = blade * 0.11;
        quad(
            &mut mesh,
            [
                origin - width,
                origin + width,
                shoulder + width,
                shoulder - width,
            ],
            MINT,
        );
        quad(
            &mut mesh,
            [shoulder - edge, shoulder + edge, tip, tip],
            MINT,
        );
    }
    draw_mesh(&mesh);
}

#[derive(Default)]
pub struct RaceHud {
    standings_open: bool,
    standings_offset: usize,
    previous: Option<Racer>,
    notice: Option<(&'static str, f64)>,
}

impl RaceHud {
    fn notice(&mut self, local: Racer, now: f64) -> Option<&'static str> {
        if let Some(previous) = self.previous.replace(local) {
            // Full restarts increment respawns without emitting a fall or reset event.
            let respawns = local.respawns.wrapping_sub(previous.respawns);
            let falls = local.effects[FALL_EFFECT].wrapping_sub(previous.effects[FALL_EFFECT]);
            let resets = local.effects[RESET_EFFECT].wrapping_sub(previous.effects[RESET_EFFECT]);
            if respawns > u16::from(falls) + u16::from(resets) {
                self.notice = None;
                return None;
            }
            let fell = falls > 0;
            let reset = resets > 0;
            let label = match (fell, reset, local.eliminated()) {
                (true, _, true) => Some("Caída · Sin vidas"),
                (true, _, false) => Some("Caída · Reaparición"),
                (false, true, true) => Some("Regreso manual · Sin vidas"),
                (false, true, false) => Some("Regreso manual al punto de control"),
                _ => None,
            };
            if let Some(label) = label {
                self.notice = Some((label, now + 1.75));
            }
        }
        self.notice
            .filter(|(_, until)| now < *until)
            .map(|(label, _)| label)
    }
}

pub fn hud(
    course: &Course,
    local: Racer,
    racers: &[Racer],
    mode: &str,
    camera: CameraMode,
    (compact_vote, training): (bool, bool),
    (watch, star_pulse, hud): (Option<Racer>, f32, &mut RaceHud),
) -> f32 {
    let width = screen_width();
    let left = ((width - 32.) * 0.53).clamp(0., 330.);
    let side = ((width - 32.) * 0.42).clamp(0., 235.);
    let top_scale = if screen_height() < 260. { 0.66 } else { 1. };
    let top = |y: f32| 16. + (y - 16.) * top_scale;
    draw_rectangle(16., 16., left, 102. * top_scale, PANEL);
    draw_rectangle(16., 16., 3., 102. * top_scale, MINT);
    fitted_text(
        course.name,
        32.,
        top(48.),
        26. * top_scale,
        left - 32.,
        TEXT,
    );
    let timer = if local.eliminated() {
        "Sin tiempo".to_owned()
    } else {
        time_label(local.ticks)
    };
    fitted_text(&timer, 32., top(80.), 28. * top_scale, left - 32., MINT);
    let status = if let Some(lives) = local.lives {
        format!(
            "Estrellas {} / {} · Vidas {lives}",
            local.stars.count_ones(),
            course.stars.len()
        )
    } else {
        format!(
            "Estrellas {} / {}",
            local.stars.count_ones(),
            course.stars.len()
        )
    };
    fitted_text(
        &status,
        32.,
        top(104.),
        (18. + star_pulse * 2.) * top_scale,
        left - 32.,
        mix(GOLD, WHITE, star_pulse * 0.65),
    );

    let mut message_y = top(122.);
    let message_height = if top_scale < 1. { 18. } else { 24. };
    let message_font = if top_scale < 1. { 14. } else { 16. };
    let baseline = message_height - 5.;
    if !local.retired()
        && let Some((index, star)) = nearest_pending_star(course, local)
        && star.z > local.position.z + 1.1
    {
        draw_rectangle(16., message_y, left, message_height, PANEL);
        fitted_text(
            &format!("Estrella {} atrás", index + 1),
            27.,
            message_y + baseline,
            message_font,
            left - 22.,
            GOLD,
        );
        message_y += message_height + 3.;
    }
    if let Some(label) = hud.notice(local, get_time()) {
        draw_rectangle(16., message_y, left, message_height, PANEL);
        fitted_text(
            label,
            27.,
            message_y + baseline,
            message_font,
            left - 22.,
            GOLD,
        );
        message_y += message_height + 3.;
    }

    if !compact_vote {
        let pointer_available = camera == CameraMode::Fixed || local.retired() || watch.is_some();
        standings(course, local, racers, mode, side, hud, pointer_available);
    }

    let y = screen_height() - 48.;
    draw_rectangle(16., y - 25., width - 32., 57., PANEL);
    let camera_hint = if let Some(target) = watch {
        format!("Viendo la cámara de Canica {}", target.id)
    } else {
        match camera {
            CameraMode::Fixed => "Cámara fija · C para cambiar".to_owned(),
            CameraMode::Manual => {
                "Cámara manual · Mueve el ratón · Rueda para acercar o alejar · C para cambiar"
                    .to_owned()
            }
        }
    };
    fitted_text(&camera_hint, 28., y - 3., 17., width - 57., MUTED);
    let controls = if local.retired() {
        "Esc para volver al menú"
    } else if local.lives.is_some() {
        "WASD o flechas · Espacio para saltar · Mayús para frenar · R para volver (−1 vida) · Mayús + R bloqueado en Tres vidas · Esc para salir"
    } else {
        "WASD o flechas · Espacio para saltar · Mayús para frenar · R para volver · Mayús + R para reiniciar · Esc para salir"
    };
    fitted_text(controls, 28., y + 22., 18., width - 57., TEXT);

    if !local.retired()
        && course.name == "Acueducto bifurcado"
        && (10. ..18.5).contains(&-local.position.z)
    {
        let label = "Izquierda: puente seguro  ·  Derecha: atajo con salto";
        let w = (text_width(label, 19.) + 28.).min(width - 32.).max(0.);
        let x = (width - w) * 0.5;
        draw_rectangle(x, y - 67., w, 34., PANEL);
        fitted_text(label, x + 14., y - 45., 19., w - 28., TEXT);
    }

    if !local.retired()
        && let Some(launch) = course.launches.iter().find(|launch| {
            let pad = &course.platforms[launch.takeoff];
            let distance = -local.position.z;
            (pad.from - 2.0..=pad.to).contains(&distance)
                && (local.position.x - pad.center_x(distance)).abs() < pad.half + 0.45
                && (local.position.y - pad.height(distance)).abs() < 2.5
        })
    {
        let (hint, color) = match launch.action {
            LaunchAction::Jump => ("Salta al final de las flechas", GOLD),
            LaunchAction::Drop => ("Sigue recto y déjate caer al rellano", MINT),
        };
        let w = (text_width(hint, 20.) + 32.).min(width - 32.).max(0.);
        let x = (width - w) * 0.5;
        draw_rectangle(x, y - 67., w, 34., PANEL);
        fitted_text(hint, x + 16., y - 45., 20., w - 32., color);
    }

    let finish = course.finish();
    if !local.retired()
        && finish.contains(local.position, 0.)
        && (local.position.y - finish.height(-local.position.z)).abs() < 2.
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
            let restart = "Mayús+R: volver a la salida";
            let content_width = if training {
                text_width(&label, 21.).max(text_width(restart, 17.))
            } else {
                text_width(&label, 21.)
            };
            let panel_width = (content_width + 32.).min((width - 32.).max(0.));
            let x = (width - panel_width) / 2.;
            let height = if training { 52. } else { 30. };
            let top = y - 28. - height;
            draw_rectangle(x, top, panel_width, height, PANEL);
            fitted_text(&label, x + 16., top + 22., 21., panel_width - 32., GOLD);
            if training {
                fitted_text(restart, x + 16., top + 43., 17., panel_width - 32., TEXT);
            }
        }
    }
    message_y
}

fn standings(
    course: &Course,
    local: Racer,
    racers: &[Racer],
    mode: &str,
    side: f32,
    hud: &mut RaceHud,
    pointer_available: bool,
) {
    let right = screen_width() - side - 16.;
    let collapsible = screen_width() < 560. && racers.len() > 1;
    let footer_top = screen_height() - 73.;
    let scale = ((footer_top - 16.) / 107.).clamp(0.35, 1.);
    let at = |y: f32| 16. + (y - 16.) * scale;
    let row_height = 22. * scale;
    let list_top = at(if collapsible { 101. } else { 50. });
    let capacity = ((footer_top - list_top) / row_height).max(0.) as usize;
    let button = Rect::new(right + 9., at(72.), (side - 18.).max(0.), 25. * scale);
    let cursor = Vec2::from(mouse_position());
    let clicked = pointer_available && is_mouse_button_pressed(MouseButton::Left);

    let mut order: Vec<_> = racers
        .iter()
        .copied()
        .filter(|racer| !collapsible || racer.id != local.id)
        .collect();
    order.sort_by_key(|racer| {
        (
            !racer.finished,
            racer.eliminated(),
            if racer.finished { racer.ticks } else { 0 },
            racer.id,
        )
    });
    let expanded = !collapsible || hud.standings_open;
    let visible = if expanded {
        capacity.min(order.len())
    } else {
        0
    };
    let end = list_top + row_height * visible as f32;
    let panel = Rect::new(right, 16., side, (end.min(footer_top) - 16.).max(0.));
    draw_rectangle(panel.x, panel.y, panel.w, panel.h, PANEL);
    fitted_text(mode, right + 13., at(42.), 18. * scale, side - 26., MUTED);

    if collapsible {
        standings_row(course, local, local.id, right, side, at(65.), scale);
        let label = if expanded {
            "Ocultar resto · Tab"
        } else {
            "Ver clasificación · Tab"
        };
        if crate::menu::button(button, label, false, cursor, clicked)
            || is_key_pressed(KeyCode::Tab)
        {
            hud.standings_open = !expanded;
            hud.standings_offset = 0;
        }
    }

    let max_offset = order.len().saturating_sub(visible);
    hud.standings_offset = hud.standings_offset.min(max_offset);
    if visible > 0 && max_offset > 0 {
        let wheel = if pointer_available && panel.contains(cursor) {
            mouse_wheel().1
        } else {
            0.
        };
        if wheel > 0. || is_key_pressed(KeyCode::PageUp) {
            hud.standings_offset = hud.standings_offset.saturating_sub(1);
        } else if wheel < 0. || is_key_pressed(KeyCode::PageDown) {
            hud.standings_offset = (hud.standings_offset + 1).min(max_offset);
        }
        let track = end - list_top;
        let thumb = track * visible as f32 / order.len() as f32;
        let position = (track - thumb) * hud.standings_offset as f32 / max_offset as f32;
        draw_rectangle(right + side - 6., list_top, 3., track, INK);
        draw_rectangle(right + side - 6., list_top + position, 3., thumb, MUTED);
    }

    for (index, racer) in order
        .iter()
        .skip(hud.standings_offset)
        .take(visible)
        .enumerate()
    {
        let baseline = list_top + 15. * scale + index as f32 * row_height;
        standings_row(course, *racer, local.id, right, side, baseline, scale);
    }
}

fn standings_row(
    course: &Course,
    racer: Racer,
    local_id: u8,
    right: f32,
    side: f32,
    y: f32,
    scale: f32,
) {
    draw_circle(
        right + 14.,
        y - 4. * scale,
        4. * scale,
        racer_color(racer.id),
    );
    let label = if racer.id == local_id {
        "Tú".to_owned()
    } else {
        format!("Canica {}", racer.id)
    };
    let score = if racer.finished {
        time_label(racer.ticks)
    } else if racer.eliminated() {
        "Sin vidas".to_owned()
    } else if let Some(lives) = racer.lives {
        format!("{} · {lives} vidas", racer.stars.count_ones())
    } else {
        format!("{}/{}", racer.stars.count_ones(), course.stars.len())
    };
    let size = 17. * scale;
    let score_width = text_width(&score, size).min((side - 34.) * 0.56);
    fitted_text(&label, right + 24., y, size, side - 41. - score_width, TEXT);
    fitted_text(
        &score,
        right + side - 11. - score_width,
        y,
        size,
        score_width,
        MUTED,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        course::COURSES,
        game::{Marble, RESET, RESTART},
    };

    #[test]
    fn cobalt_guide_preserves_the_index_of_a_missed_star() {
        let course = &COURSES[1];
        let finish = course.finish();
        let stars = (1 << course.stars.len()) - 1;
        let mut local = Racer {
            stars: stars & !1,
            position: finish.point_at(finish.from),
            ..Racer::default()
        };
        let (index, star) = nearest_pending_star(course, local).expect("one star remains");
        assert_eq!(index, 0);
        assert!(star.z > local.position.z + 1.1);
        local.stars = stars;
        assert!(nearest_pending_star(course, local).is_none());
    }

    #[test]
    fn starting_a_new_attempt_clears_the_previous_respawn_notice() {
        let course = &COURSES[0];
        let mut marble = Marble::new(1, course);
        let mut hud = RaceHud::default();
        assert_eq!(hud.notice(marble.racer, 0.), None);
        marble.step(course, RESET.into());
        assert_eq!(
            hud.notice(marble.racer, 0.1),
            Some("Regreso manual al punto de control")
        );
        marble.step(course, RESTART.into());
        assert_eq!(hud.notice(marble.racer, 0.2), None);
    }
}
