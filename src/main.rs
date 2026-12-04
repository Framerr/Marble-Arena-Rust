#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod camera;
mod course;
mod game;
mod menu;
mod net;
mod physics;
mod round;
mod view;
mod vote_view;

use camera::CameraMode;
use course::COURSES;
use game::{DriveInput, Marble, Racer, STEP};
use macroquad::prelude::*;
use menu::Menu;
use net::{Guest, Host, PORT};
use std::io;
use view::{TEXT, text};

enum Session {
    Solo(Marble),
    Host(Host),
    Guest(Guest),
}

struct Play {
    session: Session,
    course: usize,
    scene: view::Scene,
    clock: SimulationClock,
    round_epoch: Option<u32>,
    spectator: vote_view::Spectator,
}

impl Play {
    fn new(session: Session, course: usize, camera_mode: CameraMode) -> Self {
        let mut scene = view::Scene::new(&COURSES[course], 0.);
        scene.camera.mode = camera_mode;
        Self {
            session,
            course,
            scene,
            clock: SimulationClock::default(),
            round_epoch: None,
            spectator: vote_view::Spectator::default(),
        }
    }

    fn frame(&mut self, dt: f32) -> io::Result<()> {
        self.scene.camera.read_controls();
        let input = DriveInput {
            buttons: controls(),
            heading: self.scene.camera.heading(),
        };
        let course = &COURSES[self.course];
        self.clock.capture_actions(input.buttons);
        let mut racers: Vec<Racer>;
        let id;
        let mode;
        let round;
        let sync = matches!(self.session, Session::Guest(_));

        match &mut self.session {
            Session::Solo(marble) => {
                self.clock
                    .advance(dt, input, |input| marble.step(course, input));
                racers = vec![marble.racer];
                id = 1;
                mode = "Entrenamiento".to_owned();
                round = None;
            }
            Session::Host(host) => {
                host.poll()?;
                host.set_camera(self.scene.camera.settings());
                self.clock.advance(dt, input, |input| host.step(input));
                racers = host.racers().collect();
                id = 1;
                mode = format!("Anfitrión · TCP {PORT}");
                round = Some(host.round());
            }
            Session::Guest(guest) => {
                guest.camera = self.scene.camera.settings();
                guest.poll(DriveInput {
                    buttons: input.buttons | std::mem::take(&mut self.clock.pending),
                    ..input
                })?;
                racers = guest.racers.clone();
                id = guest.identity.map_or(0, |(id, _)| id);
                mode = "Partida en red".to_owned();
                round = guest.round;
            }
        }

        if let Some(round) = round {
            if round.course != self.course
                || self.round_epoch.is_some_and(|epoch| epoch != round.epoch)
            {
                self.course = round.course;
                self.scene.change_course(&COURSES[self.course]);
                self.spectator = vote_view::Spectator::default();
            }
            self.round_epoch = Some(round.epoch);
        }

        let course = &COURSES[self.course];
        if let Some(local) = racers.iter().find(|racer| racer.id == id).copied() {
            racers.sort_by_key(|racer| racer.id == id);
            let watch = round.and_then(|round| {
                if round.can_vote(local) {
                    self.spectator.followed(local, &racers)
                } else {
                    None
                }
            });
            self.scene.draw(course, &racers, local, dt, sync, watch);
            view::hud(
                course,
                local,
                &racers,
                &mode,
                self.scene.camera.mode,
                round.is_some(),
                watch,
            );
            if let Some(round) = round
                && let Some(choice) = vote_view::draw(round, local, &racers, &mut self.spectator)
            {
                match &mut self.session {
                    Session::Host(host) => host.vote(round.epoch, choice),
                    Session::Guest(guest) => guest.vote(round.epoch, choice)?,
                    Session::Solo(_) => {}
                }
            }
        } else {
            view::backdrop();
            text("Recibiendo la partida…", 25., 45., 26., TEXT);
        }
        Ok(())
    }
}

#[derive(Default)]
struct SimulationClock {
    remainder: f32,
    pending: u8,
}

impl SimulationClock {
    fn capture_actions(&mut self, buttons: u8) {
        if is_key_pressed(KeyCode::Space) {
            self.pending |= game::JUMP;
        }
        if is_key_pressed(KeyCode::R) {
            self.pending |= if buttons & game::BRAKE == 0 {
                game::RESET
            } else {
                game::RESTART
            };
        }
    }

    fn advance(&mut self, elapsed: f32, input: DriveInput, mut step: impl FnMut(DriveInput)) {
        self.remainder += elapsed;
        while self.remainder >= STEP {
            step(DriveInput {
                buttons: input.buttons | std::mem::take(&mut self.pending),
                ..input
            });
            self.remainder -= STEP;
        }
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
            } else {
                let result = session.frame(dt);
                menu.camera = session.scene.camera.mode;
                if let Err(error) = result {
                    menu.connection_closed(error);
                    play = None;
                }
            }
            clear_input_queue();
        } else if let Some(session) = menu.frame(dt) {
            play = Some(session);
        }
        next_frame().await;
    }
}
