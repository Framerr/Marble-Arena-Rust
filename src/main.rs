#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod game;
mod net;
mod view;

use game::{COURSES, Marble, Racer, STEP};
use macroquad::prelude::*;
use net::{Guest, Host, PORT};
use std::io;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use view::{MINT, MUTED, PANEL, TEXT, fitted_text, text};

enum Session {
    Solo(Marble),
    Host(Host),
    Guest(Guest),
}

struct Play {
    session: Session,
    course: usize,
    scene: view::Scene,
    accumulator: f32,
    pulse: u8,
}

impl Play {
    fn new(session: Session, course: usize) -> Self {
        Self {
            session,
            course,
            scene: view::Scene::new(&COURSES[course], course, 0.),
            accumulator: 0.,
            pulse: 0,
        }
    }

    fn frame(&mut self, dt: f32) -> io::Result<()> {
        let buttons = controls();
        let course = &COURSES[self.course];
        if is_key_pressed(KeyCode::Space) {
            self.pulse |= game::JUMP;
        }
        if is_key_pressed(KeyCode::R) {
            self.pulse |= if buttons & game::BRAKE == 0 {
                game::RESET
            } else {
                game::RESTART
            };
        }
        self.accumulator += dt.min(0.10);
        if let Session::Host(host) = &mut self.session {
            host.poll()?;
        }
        let mut racers: Vec<Racer>;
        let id;
        let mode;
        let sync = matches!(self.session, Session::Guest(_));

        let mut step = |advance: &mut dyn FnMut(u8)| {
            while self.accumulator >= STEP {
                advance(buttons | std::mem::take(&mut self.pulse));
                self.accumulator -= STEP;
            }
        };

        match &mut self.session {
            Session::Solo(marble) => {
                step(&mut |buttons| marble.step(course, buttons));
                racers = vec![marble.racer];
                id = 1;
                mode = "Entrenamiento".to_owned();
            }
            Session::Host(host) => {
                step(&mut |buttons| host.step(course, buttons));
                racers = host.racers().collect();
                id = 1;
                mode = format!("Anfitrión · TCP {PORT}");
            }
            Session::Guest(guest) => {
                guest.poll(buttons | std::mem::take(&mut self.pulse))?;
                racers = guest.racers.clone();
                id = if let Some((id, course)) = guest.identity {
                    if self.course != course {
                        self.course = course;
                        self.scene = view::Scene::new(&COURSES[course], course, 0.);
                    }
                    id
                } else {
                    0
                };
                mode = "Partida en red".to_owned();
                self.accumulator = 0.;
            }
        }

        let course = &COURSES[self.course];
        if let Some(local) = racers.iter().find(|racer| racer.id == id).copied() {
            racers.sort_by_key(|racer| racer.id == id);
            self.scene.draw(course, &racers, local, dt, sync);
            view::hud(course, local, &racers, &mode);
        } else {
            view::backdrop();
            text("Recibiendo la partida…", 25., 45., 26., TEXT);
        }
        Ok(())
    }
}

fn controls() -> u8 {
    let either = |a, b| u8::from(is_key_down(a) || is_key_down(b));
    [
        (KeyCode::A, KeyCode::Left, game::LEFT),
        (KeyCode::D, KeyCode::Right, game::RIGHT),
        (KeyCode::W, KeyCode::Up, game::FORWARD),
        (KeyCode::S, KeyCode::Down, game::BACK),
        (KeyCode::LeftShift, KeyCode::RightShift, game::BRAKE),
        (KeyCode::Space, KeyCode::Space, game::JUMP),
    ]
    .into_iter()
    .fold(0, |buttons, (a, b, flag)| buttons | (either(a, b) * flag))
}

struct Menu {
    course: usize,
    preview: view::Scene,
    address: String,
    editing: bool,
    connecting: Option<Receiver<io::Result<Guest>>>,
    status: String,
}

impl Menu {
    fn new() -> Self {
        Self {
            course: 0,
            preview: view::Scene::new(&COURSES[0], 0, -4.5),
            address: String::new(),
            editing: false,
            connecting: None,
            status: String::new(),
        }
    }

    fn frame(&mut self, dt: f32) -> Option<Play> {
        if let Some(receiver) = &self.connecting {
            match receiver.try_recv() {
                Ok(Ok(guest)) => {
                    self.connecting = None;
                    self.status.clear();
                    return Some(Play::new(Session::Guest(guest), self.course));
                }
                Ok(Err(error)) => {
                    self.status = format!("No se pudo conectar · {error}");
                    self.connecting = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.status = "Se interrumpió el intento de conexión.".to_owned();
                    self.connecting = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let course = &COURSES[self.course];
        let marble = Racer {
            id: 1,
            position: vec3(1.7, 0.46, 1.4),
            ..Racer::default()
        };
        self.preview.draw(course, &[marble], marble, dt, false);

        let width = screen_width();
        let height = screen_height();
        let panel_width = width.clamp(1., 490.);
        draw_rectangle(
            0.,
            0.,
            panel_width,
            height,
            Color::from_rgba(12, 21, 33, 248),
        );
        if width > panel_width {
            draw_rectangle(
                panel_width,
                0.,
                2.,
                height,
                Color::from_rgba(68, 109, 124, 255),
            );
        }
        let x = (panel_width * 0.075).clamp(12., 36.);
        let w = (panel_width - x * 2.).max(40.);
        let scale = (height / 650.).clamp(0.54, 1.);
        let y = ((height - 620. * scale) * 0.35).max(5.);
        let at = |line: f32| y + line * scale;
        let clicked = is_mouse_button_pressed(MouseButton::Left);
        let cursor = Vec2::from(mouse_position());
        draw_rectangle(x, at(31.), 34., 3., MINT);
        fitted_text("Marble Arena", x, at(82.), 53. * scale, w, TEXT);
        fitted_text(
            "Contrarreloj de canicas",
            x,
            at(118.),
            23. * scale,
            w,
            MUTED,
        );

        fitted_text("Circuito", x, at(172.), 19. * scale, w, MINT);
        for (index, candidate) in COURSES.iter().enumerate() {
            let item = Rect::new(x, at(184. + 55. * index as f32), w, 49. * scale);
            if button(
                item,
                candidate.name,
                self.course == index,
                cursor,
                clicked && self.connecting.is_none(),
            ) {
                self.course = index;
                self.preview = view::Scene::new(candidate, index, -4.5);
            }
        }
        fitted_text(
            COURSES[self.course].description,
            x,
            at(315.),
            17. * scale,
            w,
            MUTED,
        );

        let gap = 9.;
        let half = (w - gap) / 2.;
        let can_start = clicked && self.connecting.is_none();
        if button(
            Rect::new(x, at(348.), half, 51. * scale),
            "Jugar solo",
            true,
            cursor,
            can_start,
        ) {
            self.status.clear();
            return Some(Play::new(
                Session::Solo(Marble::new(1, &COURSES[self.course])),
                self.course,
            ));
        }
        if button(
            Rect::new(x + half + gap, at(348.), half, 51. * scale),
            "Crear partida",
            false,
            cursor,
            can_start,
        ) {
            match Host::bind(self.course) {
                Ok(host) => {
                    self.status.clear();
                    return Some(Play::new(Session::Host(host), self.course));
                }
                Err(error) => self.status = format!("No se pudo abrir el puerto {PORT} · {error}"),
            }
        }

        fitted_text("Dirección del anfitrión", x, at(447.), 19. * scale, w, MINT);
        let field = Rect::new(x, at(460.), w, 46. * scale);
        if clicked {
            self.editing = field.contains(cursor);
        }
        while let Some(c) = get_char_pressed() {
            if self.editing
                && self.address.len() < 90
                && (c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
            {
                self.address.push(c);
            }
        }
        if self.editing && is_key_pressed(KeyCode::Backspace) {
            self.address.pop();
        }
        draw_rectangle(field.x, field.y, field.w, field.h, PANEL);
        draw_rectangle_lines(
            field.x,
            field.y,
            field.w,
            field.h,
            1.,
            if self.editing {
                MINT
            } else {
                Color::from_rgba(65, 92, 113, 255)
            },
        );
        let (display, color) = if self.address.is_empty() {
            ("IP del anfitrión", MUTED)
        } else {
            (self.address.as_str(), TEXT)
        };
        fitted_text(
            display,
            x + 12.,
            field.y + field.h * 0.65,
            20. * scale,
            w - 24.,
            color,
        );

        let joining = self.connecting.is_some();
        let enter = self.editing && is_key_pressed(KeyCode::Enter);
        let join_button = button(
            Rect::new(x, at(518.), w, 47. * scale),
            if joining {
                "Conectando…"
            } else {
                "Unirse por IP"
            },
            false,
            cursor,
            can_start,
        );
        if !joining && (join_button || enter) {
            if self.address.is_empty() {
                self.status = "Introduce la IP del anfitrión.".to_owned();
            } else {
                let address = self.address.clone();
                let (sender, receiver) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(Guest::connect(&address));
                });
                self.connecting = Some(receiver);
                self.status.clear();
            }
        }
        if self.status.is_empty() {
            fitted_text(
                &format!("Hasta 8 jugadores · Puerto TCP {PORT}"),
                x,
                at(604.),
                17. * scale,
                w,
                MUTED,
            );
        } else {
            fitted_text(
                &self.status,
                x,
                at(604.),
                17. * scale,
                w,
                Color::from_rgba(255, 170, 140, 255),
            );
        }
        None
    }
}

fn button(rect: Rect, label: &str, primary: bool, cursor: Vec2, clicked: bool) -> bool {
    let hover = rect.contains(cursor);
    let background = match (primary, hover) {
        (true, true) => Color::from_rgba(42, 102, 98, 255),
        (true, false) => Color::from_rgba(26, 71, 72, 255),
        (false, true) => Color::from_rgba(34, 54, 75, 255),
        _ => PANEL,
    };
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, background);
    draw_rectangle_lines(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        1.,
        if primary || hover {
            MINT
        } else {
            Color::from_rgba(65, 92, 113, 255)
        },
    );
    fitted_text(
        label,
        rect.x + 12.,
        rect.y + rect.h * 0.64,
        (rect.h * 0.44).min(21.),
        rect.w - 24.,
        if primary { MINT } else { TEXT },
    );
    hover && clicked
}

fn window() -> Conf {
    Conf {
        window_title: "Marble Arena Rust".to_owned(),
        window_width: 1190,
        window_height: 720,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window)]
async fn main() {
    prevent_quit();
    let mut menu = Menu::new();
    let mut play: Option<Play> = None;
    loop {
        if is_quit_requested() {
            break;
        }
        let dt = get_frame_time().clamp(0., 0.1);
        if let Some(session) = &mut play {
            if is_key_pressed(KeyCode::Escape) {
                play = None;
            } else if let Err(error) = session.frame(dt) {
                menu.status = format!("Se cerró la partida · {error}");
                play = None;
            }
            clear_input_queue();
        } else if let Some(session) = menu.frame(dt) {
            menu.editing = false;
            play = Some(session);
        }
        next_frame().await;
    }
}
