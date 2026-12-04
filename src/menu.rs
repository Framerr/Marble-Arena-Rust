use crate::{
    Play, Session,
    camera::CameraMode,
    course::COURSES,
    game::{Marble, RaceMode, Racer},
    net::{Guest, Host, PORT},
    physics::RADIUS,
    view::{self, MINT, MUTED, PANEL, TEXT, fitted_text},
};
use macroquad::prelude::*;
use std::{
    io,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Solo,
    Host,
    Join,
    Settings,
}

struct Layout {
    x: f32,
    y: f32,
    width: f32,
    scale: f32,
    cursor: Vec2,
    clicked: bool,
}

impl Layout {
    fn new() -> Self {
        let scale = (screen_height() / 610.).min(1.0);
        let width = (screen_width() - 24.).clamp(0., 470.);
        let x = ((screen_width() - width) * 0.13).max(0.);
        let y = (screen_height() - 520. * scale) * 0.48;
        Self {
            x,
            y,
            width,
            scale,
            cursor: Vec2::from(mouse_position()),
            clicked: is_mouse_button_pressed(MouseButton::Left),
        }
    }

    fn area(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::new(
            self.x + x,
            self.y + y * self.scale,
            width.max(0.),
            height * self.scale,
        )
    }

    fn action(&self, y: f32, label: &str, primary: bool) -> bool {
        button(
            self.area(22., y, self.width - 44., 48.),
            label,
            primary,
            self.cursor,
            self.clicked,
        )
    }

    fn title(&self, title: &str, progress: f32) {
        let pad = self.area(0., 0., self.width, 520.);
        draw_rectangle(pad.x, pad.y + (1. - progress) * 8., pad.w, pad.h, PANEL);
        draw_rectangle(pad.x, pad.y, pad.w, 3., MINT);
        self.label(22., 66., title, 36., self.width - 44., TEXT);
    }

    fn label(&self, x: f32, y: f32, value: &str, size: f32, width: f32, color: Color) {
        fitted_text(
            value,
            self.x + x,
            self.y + y * self.scale,
            size * self.scale,
            width,
            color,
        );
    }
}

pub struct Menu {
    page: Page,
    course: usize,
    mode: RaceMode,
    preview: view::Scene,
    pub camera: CameraMode,
    reduced: bool,
    fullscreen: bool,
    window_geometry: crate::storage::WindowGeometry,
    vsync: bool,
    startup_vsync: bool,
    fps_limit: u16,
    page_started: f64,
    address: Address,
    editing: bool,
    connecting: Option<Receiver<io::Result<Guest>>>,
    status: String,
}

impl Menu {
    pub fn new() -> Self {
        let vsync = crate::storage::vsync();
        let fullscreen = crate::storage::fullscreen();
        let window_geometry = crate::storage::WindowGeometry::load().unwrap_or_default();
        if !fullscreen {
            restore_window_position(window_geometry.position);
        }
        Self {
            page: Page::Home,
            course: 0,
            mode: RaceMode::Classic,
            preview: view::Scene::new(&COURSES[0], -4.5),
            camera: CameraMode::default(),
            reduced: crate::storage::reduced_motion(),
            fullscreen,
            window_geometry,
            vsync,
            startup_vsync: vsync,
            fps_limit: crate::storage::fps_limit(),
            page_started: get_time(),
            address: Address::default(),
            editing: false,
            connecting: None,
            status: String::new(),
        }
    }

    pub fn toggle_fullscreen(&mut self) {
        self.fullscreen = !self.fullscreen;
        let saved_geometry = if self.fullscreen {
            self.window_geometry = crate::storage::WindowGeometry {
                width: screen_width().round().max(1.) as i32,
                height: screen_height().round().max(1.) as i32,
                position: window_position(),
            };
            self.window_geometry.save()
        } else {
            Ok(())
        };

        set_fullscreen(self.fullscreen);
        if !self.fullscreen {
            request_new_screen_size(
                self.window_geometry.width as f32,
                self.window_geometry.height as f32,
            );
            restore_window_position(self.window_geometry.position);
        }
        let saved_mode = crate::storage::save_fullscreen(self.fullscreen);
        self.status = if saved_geometry.is_ok() && saved_mode.is_ok() {
            String::new()
        } else {
            "No se pudo guardar el modo o la posición de pantalla".to_owned()
        };
    }

    pub fn frame_interval(&self) -> Option<Duration> {
        // VSync's swap interval is applied at startup by the window backend.
        (!self.startup_vsync && self.fps_limit != 0)
            .then(|| Duration::from_secs_f64(1. / f64::from(self.fps_limit)))
    }

    pub fn connection_closed(&mut self, error: io::Error) {
        self.status = format!("Se cerró la partida · {error}");
    }

    pub fn frame(&mut self, dt: f32) -> Option<Play> {
        if let Some(result) = self.try_connection() {
            return Some(result);
        }
        let course = &COURSES[self.course];
        let marble = Racer {
            id: 1,
            position: course.start() + vec3(1.4, RADIUS, 0.9),
            ..Racer::default()
        };
        self.preview.reduced = self.reduced;
        self.preview
            .draw(course, &[marble], marble, dt, false, None);

        let layout = Layout::new();
        let title = match self.page {
            Page::Home => "Marble Arena",
            Page::Solo => "Jugar solo",
            Page::Host => "Crear partida",
            Page::Join => "Unirse por IP",
            Page::Settings => "Ajustes",
        };
        let progress = if self.reduced {
            1.
        } else {
            ((get_time() - self.page_started) / 0.17).clamp(0., 1.) as f32
        };
        layout.title(title, progress);
        crate::navigation::begin(!self.editing);
        let page = self.page;
        if page != Page::Home && is_key_pressed(KeyCode::Escape) {
            self.go_to(Page::Home);
            return None;
        }
        let game = match self.page {
            Page::Home => {
                self.home(&layout);
                None
            }
            Page::Solo | Page::Host => self.create(&layout),
            Page::Join => {
                self.join(&layout);
                None
            }
            Page::Settings => {
                self.settings(&layout);
                None
            }
        };
        if page == self.page && page != Page::Home && layout.action(463., "Volver", false) {
            self.go_to(Page::Home);
        }
        if !self.status.is_empty() {
            layout.label(
                22.,
                match self.page {
                    Page::Home => 485.,
                    Page::Settings => 456.,
                    _ => 452.,
                },
                &self.status,
                17.,
                layout.width - 44.,
                Color::from_rgba(255, 170, 140, 255),
            );
        }
        crate::navigation::end();
        game
    }

    fn go_to(&mut self, page: Page) {
        self.page = page;
        self.page_started = get_time();
        crate::navigation::reset_to(if page == Page::Solo { COURSES.len() } else { 0 });
        self.status.clear();
        self.editing = false;
        self.address.selected = false;
        self.connecting = None;
    }

    fn home(&mut self, layout: &Layout) {
        for (page, label, y) in [
            (Page::Solo, "Jugar solo", 119.),
            (Page::Host, "Crear partida", 185.),
            (Page::Join, "Unirse por IP", 251.),
            (Page::Settings, "Ajustes", 317.),
        ] {
            if layout.action(y, label, page == Page::Solo) {
                self.go_to(page);
            }
        }
        while get_char_pressed().is_some() {}
    }

    fn create(&mut self, layout: &Layout) -> Option<Play> {
        let host = self.page == Page::Host;
        let width = layout.width - 44.;
        let half = (width - 10.) / 2.;
        layout.label(22., 103., "Circuito inicial", 19., width, MINT);
        for (index, candidate) in COURSES.iter().enumerate() {
            let item = layout.area(
                22. + (index % 2) as f32 * (half + 10.),
                116. + (index / 2) as f32 * 44.,
                half,
                36.,
            );
            if button(
                item,
                candidate.name,
                self.course == index,
                layout.cursor,
                layout.clicked,
            ) {
                self.course = index;
                self.preview.change_course(candidate);
            }
        }
        let course = &COURSES[self.course];
        layout.label(22., 259., course.difficulty, 17., width, MINT);
        layout.label(22., 281., course.description, 17., width, MUTED);
        if host {
            layout.label(22., 307., "Modo de juego", 17., width, MINT);
            for (index, mode) in [RaceMode::Classic, RaceMode::ThreeLives]
                .into_iter()
                .enumerate()
            {
                let item = layout.area(22. + index as f32 * (half + 10.), 317., half, 36.);
                if button(
                    item,
                    mode.label(),
                    self.mode == mode,
                    layout.cursor,
                    layout.clicked,
                ) {
                    self.mode = mode;
                }
            }
            let hint = if self.mode == RaceMode::ThreeLives {
                "Tres vidas por circuito. Cada caída o vuelta al control gasta una."
            } else {
                "Vidas ilimitadas y contacto suave entre canicas."
            };
            layout.label(22., 374., hint, 17., width, MUTED);
        }
        if !layout.action(385., if host { "Abrir sala" } else { "Empezar" }, true) {
            return None;
        }
        let session = if host {
            match Host::bind(self.course, self.mode) {
                Ok(host) => Session::Host(host),
                Err(error) => {
                    self.status = format!("No se pudo abrir el puerto {PORT} · {error}");
                    return None;
                }
            }
        } else {
            Session::Solo(Marble::new(1, course))
        };
        let play = Play::new(session, self.course, self.camera, self.reduced);
        self.go_to(Page::Home);
        Some(play)
    }

    fn settings(&mut self, layout: &Layout) {
        let width = layout.width - 44.;
        let half = (width - 10.) / 2.;
        layout.label(22., 105., "Cámara", 22., width, MINT);
        for (index, mode) in [CameraMode::Fixed, CameraMode::Manual]
            .into_iter()
            .enumerate()
        {
            let item = layout.area(22. + index as f32 * (half + 10.), 116., half, 42.);
            if button(
                item,
                mode.label(),
                self.camera == mode,
                layout.cursor,
                layout.clicked,
            ) {
                self.camera = mode;
            }
        }
        layout.label(
            22.,
            180.,
            "C permite cambiar de cámara durante la partida.",
            18.,
            width,
            MUTED,
        );
        layout.label(
            22.,
            203.,
            "En modo manual, mueve el ratón y usa la rueda.",
            18.,
            width,
            MUTED,
        );
        if layout.action(
            214.,
            if self.reduced {
                "Movimiento reducido: sí"
            } else {
                "Movimiento reducido: no"
            },
            self.reduced,
        ) {
            self.reduced = !self.reduced;
            self.status = match crate::storage::save_reduced_motion(self.reduced) {
                Ok(()) => String::new(),
                Err(_) => "No se pudo guardar Movimiento reducido".to_owned(),
            };
        }
        if button(
            layout.area(22., 270., half, 44.),
            if self.fullscreen {
                "Completa sin bordes"
            } else {
                "Ventana"
            },
            false,
            layout.cursor,
            layout.clicked,
        ) {
            self.toggle_fullscreen();
        }
        if button(
            layout.area(32. + half, 270., half, 44.),
            if self.vsync {
                "VSync: sí"
            } else {
                "VSync: no"
            },
            self.vsync,
            layout.cursor,
            layout.clicked,
        ) {
            let enabled = !self.vsync;
            self.status = match crate::storage::save_vsync(enabled) {
                Ok(()) => {
                    self.vsync = enabled;
                    String::new()
                }
                Err(_) => "No se pudo guardar VSync".to_owned(),
            };
        }
        let disabled = Color::from_rgba(113, 132, 148, 255);
        layout.label(
            22.,
            338.,
            "Límite de FPS",
            19.,
            width,
            if self.vsync { disabled } else { MINT },
        );
        let cell = (width - 20.) / 3.;
        for (index, fps) in crate::storage::FPS_LIMITS.into_iter().enumerate() {
            let item = layout.area(
                22. + (index % 3) as f32 * (cell + 10.),
                346. + (index / 3) as f32 * 46.,
                cell,
                40.,
            );
            let label = if fps == 0 {
                "Sin límite".to_owned()
            } else {
                fps.to_string()
            };
            if self.vsync {
                draw_rectangle(item.x, item.y, item.w, item.h, PANEL);
                let color = if self.fps_limit == fps {
                    draw_rectangle_lines(item.x, item.y, item.w, item.h, 1., disabled);
                    disabled
                } else {
                    Color::from_rgba(88, 104, 119, 255)
                };
                fitted_text(
                    &label,
                    item.x + 12.,
                    item.y + item.h * 0.64,
                    (item.h * 0.44).min(21.),
                    item.w - 24.,
                    color,
                );
            } else if button(
                item,
                &label,
                self.fps_limit == fps,
                layout.cursor,
                layout.clicked,
            ) {
                self.fps_limit = fps;
                self.status = match crate::storage::save_fps_limit(fps) {
                    Ok(()) => String::new(),
                    Err(_) => "No se pudo guardar el límite de FPS".to_owned(),
                };
            }
        }
        if self.vsync != self.startup_vsync && self.status.is_empty() {
            layout.label(
                22.,
                456.,
                "Reabre el juego para aplicar VSync.",
                17.,
                width,
                MUTED,
            );
        }
    }

    fn try_connection(&mut self) -> Option<Play> {
        match self.connecting.as_ref()?.try_recv() {
            Ok(Ok(guest)) => {
                let play = Play::new(
                    Session::Guest(guest),
                    self.course,
                    self.camera,
                    self.reduced,
                );
                self.go_to(Page::Home);
                Some(play)
            }
            Ok(Err(error)) => {
                self.status = format!("No se pudo conectar · {error}");
                self.connecting = None;
                None
            }
            Err(TryRecvError::Disconnected) => {
                self.status = "Se interrumpió el intento de conexión.".to_owned();
                self.connecting = None;
                None
            }
            Err(TryRecvError::Empty) => None,
        }
    }

    fn join(&mut self, layout: &Layout) {
        layout.label(
            22.,
            124.,
            "Dirección del anfitrión",
            21.,
            layout.width - 44.,
            MINT,
        );
        let field = layout.area(22., 142., layout.width - 44., 48.);
        let (focused, keyboard_field) =
            crate::navigation::button(field, layout.clicked && field.contains(layout.cursor));
        if layout.clicked || keyboard_field {
            self.editing =
                (field.contains(layout.cursor) || keyboard_field) && self.connecting.is_none();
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
            if self.editing || focused { MINT } else { MUTED },
        );
        let (display, color) = if self.address.value.is_empty() {
            ("IP del anfitrión · Ctrl+V", MUTED)
        } else {
            (self.address.value.as_str(), TEXT)
        };
        if self.editing && self.address.selected && !self.address.value.is_empty() {
            draw_rectangle(
                field.x + 8.,
                field.y + field.h * 0.17,
                (field.w - 16.).max(0.),
                field.h * 0.66,
                Color::from_rgba(47, 86, 109, 255),
            );
        }
        fitted_text(
            display,
            field.x + 12.,
            field.y + field.h * 0.65,
            20. * layout.scale,
            field.w - 24.,
            color,
        );

        let joining = self.connecting.is_some();
        let submit = layout.action(
            212.,
            if joining { "Conectando…" } else { "Unirse" },
            !joining,
        );
        if !joining
            && (submit || (self.editing && !keyboard_field && crate::navigation::enter_pressed()))
        {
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
                self.editing = false;
            }
        }
    }
}

fn window_position() -> Option<(i32, i32)> {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        let (x, y) = macroquad::miniquad::window::get_window_position();
        Some((x as i32, y as i32))
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    None
}

fn restore_window_position(position: Option<(i32, i32)>) {
    if let Some((x, y)) = position {
        macroquad::miniquad::window::set_window_position(x as u32, y as u32);
    }
}

pub fn button(rect: Rect, label: &str, primary: bool, cursor: Vec2, clicked: bool) -> bool {
    let hover = rect.contains(cursor);
    let (focused, keyboard) = crate::navigation::button(rect, hover && clicked);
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
    if focused {
        draw_rectangle_lines(
            rect.x + 2.,
            rect.y + 2.,
            (rect.w - 4.).max(0.),
            (rect.h - 4.).max(0.),
            2.,
            WHITE,
        );
    }
    (hover && clicked) || keyboard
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
