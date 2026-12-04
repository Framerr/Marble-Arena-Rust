use crate::{
    Play, Session,
    camera::CameraMode,
    course::COURSES,
    game::{Marble, Racer},
    net::{Guest, Host, PORT},
    physics::RADIUS,
    view::{self, MINT, MUTED, PANEL, TEXT, fitted_text},
};
use macroquad::prelude::*;
use std::{
    io,
    sync::mpsc::{self, Receiver, TryRecvError},
};

#[derive(Default)]
struct Address {
    value: String,
    selected: bool,
}

impl Address {
    fn insert(&mut self, value: &str) -> bool {
        let start = if self.selected { 0 } else { self.value.len() };
        if value.is_empty()
            || value.len() > 90 - start
            || !value.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b':')
            })
        {
            return false;
        }
        self.value.truncate(start);
        self.value.push_str(value);
        self.selected = false;
        true
    }

    fn backspace(&mut self) {
        if self.selected {
            self.value.clear();
            self.selected = false;
        } else {
            self.value.pop();
        }
    }
}

pub struct Menu {
    course: usize,
    preview: view::Scene,
    pub camera: CameraMode,
    address: Address,
    editing: bool,
    connecting: Option<Receiver<io::Result<Guest>>>,
    status: String,
}

impl Menu {
    pub fn new() -> Self {
        Self {
            course: 0,
            preview: view::Scene::new(&COURSES[0], -4.5),
            camera: CameraMode::default(),
            address: Address::default(),
            editing: false,
            connecting: None,
            status: String::new(),
        }
    }

    pub fn connection_closed(&mut self, error: io::Error) {
        self.status = format!("Se cerró la partida · {error}");
    }

    pub fn frame(&mut self, dt: f32) -> Option<Play> {
        if let Some(receiver) = &self.connecting {
            match receiver.try_recv() {
                Ok(Ok(guest)) => {
                    self.connecting = None;
                    self.status.clear();
                    self.editing = false;
                    return Some(Play::new(Session::Guest(guest), self.course, self.camera));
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
            position: course.start() + vec3(1.4, RADIUS, 0.9),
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

        let gap = 9.;
        let half = (w - gap) / 2.;
        fitted_text("Circuito", x, at(163.), 19. * scale, half, MINT);
        fitted_text(
            COURSES[self.course].difficulty,
            x + half + gap,
            at(163.),
            17. * scale,
            half,
            MUTED,
        );
        for (index, candidate) in COURSES.iter().enumerate() {
            let item = Rect::new(
                x + (index % 2) as f32 * (half + gap),
                at(174. + 44. * (index / 2) as f32),
                half,
                38. * scale,
            );
            if button(
                item,
                candidate.name,
                self.course == index,
                cursor,
                clicked && self.connecting.is_none(),
            ) {
                self.course = index;
                self.preview = view::Scene::new(candidate, -4.5);
            }
        }
        fitted_text(
            COURSES[self.course].description,
            x,
            at(326.),
            18. * scale,
            w,
            MUTED,
        );

        let can_start = clicked && self.connecting.is_none();
        if button(
            Rect::new(x, at(348.), half, 51. * scale),
            "Jugar solo",
            true,
            cursor,
            can_start,
        ) {
            self.status.clear();
            self.editing = false;
            return Some(Play::new(
                Session::Solo(Marble::new(1, &COURSES[self.course])),
                self.course,
                self.camera,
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
                    self.editing = false;
                    return Some(Play::new(Session::Host(host), self.course, self.camera));
                }
                Err(error) => self.status = format!("No se pudo abrir el puerto {PORT} · {error}"),
            }
        }

        let label_width = w * 0.26;
        let option = (w - label_width - gap) / 2.;
        fitted_text("Cámara", x, at(427.), 18. * scale, label_width, MINT);
        for (index, mode) in [CameraMode::Fixed, CameraMode::Manual]
            .into_iter()
            .enumerate()
        {
            if button(
                Rect::new(
                    x + label_width + (option + gap) * index as f32,
                    at(405.),
                    option,
                    30. * scale,
                ),
                mode.label(),
                self.camera == mode,
                cursor,
                clicked,
            ) {
                self.camera = mode;
            }
        }

        fitted_text("Dirección del anfitrión", x, at(447.), 19. * scale, w, MINT);
        let field = Rect::new(x, at(460.), w, 46. * scale);
        if clicked {
            self.editing = field.contains(cursor);
            self.address.selected = false;
        }
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        if self.editing {
            if ctrl && is_key_pressed(KeyCode::A) {
                self.address.selected = true;
            }
            if ctrl
                && is_key_pressed(KeyCode::V)
                && let Some(clipboard) = macroquad::miniquad::window::clipboard_get()
            {
                if self.address.insert(clipboard.trim()) {
                    self.status.clear();
                } else {
                    self.status = "El portapapeles no contiene una dirección válida.".to_owned();
                }
            }
            if is_key_pressed(KeyCode::Backspace) || is_key_pressed(KeyCode::Delete) {
                self.address.backspace();
            }
        }
        while let Some(c) = get_char_pressed() {
            if self.editing && !ctrl {
                self.address.insert(c.encode_utf8(&mut [0; 4]));
            }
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
        let (display, color) = if self.address.value.is_empty() {
            ("IP del anfitrión · Ctrl+V", MUTED)
        } else {
            (self.address.value.as_str(), TEXT)
        };
        if self.editing && self.address.selected && !self.address.value.is_empty() {
            draw_rectangle(
                x + 8.,
                field.y + field.h * 0.17,
                w - 16.,
                field.h * 0.66,
                Color::from_rgba(47, 86, 109, 255),
            );
        }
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
            if self.address.value.is_empty() {
                self.status = "Introduce la IP del anfitrión.".to_owned();
            } else {
                let address = self.address.value.clone();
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

pub fn button(rect: Rect, label: &str, primary: bool, cursor: Vec2, clicked: bool) -> bool {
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

#[cfg(test)]
mod tests {
    use super::Address;

    #[test]
    fn paste_appends_or_replaces_the_selection_and_preserves_a_valid_address_on_failure() {
        let mut address = Address::default();
        assert!(address.insert("127.0.0.1"));
        assert!(address.insert(":40727"));
        assert_eq!(address.value, "127.0.0.1:40727");
        address.selected = true;
        assert!(!address.insert(
            "192.168.1.1
192.168.1.2"
        ));
        assert_eq!(address.value, "127.0.0.1:40727");
        assert!(address.insert("host.tailnet.ts.net"));
        assert_eq!(address.value, "host.tailnet.ts.net");
    }
}
