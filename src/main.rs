#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod camera;
mod course;
mod feedback;
mod game;
mod menu;
mod navigation;
mod net;
mod physics;
mod records;
mod round;
mod storage;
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
    records: Option<records::Records>,
}

impl Drop for Play {
    fn drop(&mut self) {
        self.scene.camera.release_cursor();
    }
}

impl Play {
    fn new(session: Session, course: usize, camera_mode: CameraMode, reduced: bool) -> Self {
        let mut scene = view::Scene::new(&COURSES[course], 0.);
        scene.camera.mode = camera_mode;
        scene.reduced = reduced;
        let records = (matches!(session, Session::Solo(_))
            && COURSES[course].name == "Acueducto bifurcado")
            .then(records::Records::load);
        Self {
            records,
            session,
            course,
            scene,
            clock: SimulationClock::default(),
            round_epoch: None,
            spectator: vote_view::Spectator::default(),
        }
    }

    fn frame(&mut self, elapsed: f32) -> io::Result<()> {
        let can_capture = match &self.session {
            Session::Solo(marble) => !marble.racer.retired(),
            Session::Host(host) => host
                .racers()
                .next()
                .is_some_and(|racer| !host.round().can_vote(racer)),
            Session::Guest(guest) => {
                guest
                    .identity
                    .zip(guest.round)
                    .is_some_and(|((id, _), round)| {
                        guest
                            .racers
                            .iter()
                            .any(|&racer| racer.id == id && !round.can_vote(racer))
                    })
            }
        };
        self.scene.camera.read_controls(can_capture);
        let dt = elapsed.min(0.1);
        let lost_ticks = self.clock.discarded_ticks(elapsed, dt);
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
                marble.credit_elapsed(lost_ticks);
                self.clock.advance(dt, input, |input| {
                    marble.step(course, input);
                    if let Some(records) = &mut self.records {
                        records.observe(marble);
                    }
                });
                racers = vec![marble.racer];
                id = 1;
                mode = "Entrenamiento".to_owned();
                round = None;
            }
            Session::Host(host) => {
                host.poll()?;
                host.credit_elapsed(lost_ticks);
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
            let voting = round.is_some_and(|round| round.can_vote(local));
            if voting || local.retired() {
                self.scene.camera.release_cursor();
            }
            if let Some(records) = &mut self.records {
                if is_key_pressed(KeyCode::G) {
                    records.ghost_visible = !records.ghost_visible;
                }
                self.scene.ghost = records.ghost_at(local.ticks);
            }
            self.scene.draw(course, &racers, local, dt, sync, watch);
            view::hud(
                course,
                local,
                &racers,
                &mode,
                self.scene.camera.mode,
                voting && !self.spectator.is_minimized(),
                (watch, self.scene.star_pulse()),
            );
            if round.is_none() && local.finished {
                navigation::begin(true);
                let result = self.records.as_ref().map(records::Records::finish_summary);
                let celebration = self
                    .records
                    .as_ref()
                    .and_then(|records| records.celebration(self.scene.reduced));
                if view::solo_finish(local.ticks, result.as_deref(), celebration) {
                    self.clock.pending |= game::RESET;
                }
                navigation::end();
            } else if let Some(records) = &self.records {
                records.draw();
            }
            if voting {
                navigation::begin(true);
            }
            let choice = round.and_then(|round| {
                vote_view::draw(
                    round,
                    local,
                    &racers,
                    &mut self.spectator,
                    self.scene.reduced,
                )
            });
            navigation::end();
            if let Some((round, choice)) = round.zip(choice) {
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
    discarded: f64,
}

impl SimulationClock {
    fn discarded_ticks(&mut self, elapsed: f32, simulated: f32) -> u32 {
        self.discarded += f64::from(elapsed - simulated) * f64::from(game::HZ);
        let ticks = self.discarded.floor() as u32;
        self.discarded -= f64::from(ticks);
        ticks
    }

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

const DEFAULT_WINDOW_SIZE: (i32, i32) = (1190, 720);

fn window() -> Conf {
    let mut conf = Conf {
        window_title: "Marble Arena Rust".to_owned(),
        window_width: DEFAULT_WINDOW_SIZE.0,
        window_height: DEFAULT_WINDOW_SIZE.1,
        window_resizable: true,
        fullscreen: storage::fullscreen(),
        sample_count: 4,
        ..Default::default()
    };
    conf.platform.swap_interval = Some(i32::from(storage::vsync()));
    conf
}

#[macroquad::main(window)]
async fn main() {
    prevent_quit();
    feedback::init().await;
    let mut menu = Menu::new();
    let mut play: Option<Play> = None;
    loop {
        if is_quit_requested() {
            break;
        }
        let dt = get_frame_time().max(0.);
        if let Some(session) = &mut play {
            if is_key_pressed(KeyCode::Escape) {
                navigation::reset();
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
        } else if let Some(session) = menu.frame(dt.min(0.1)) {
            play = Some(session);
        }
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_frames_keep_race_time_without_catching_up_physics() {
        let course = &COURSES[0];
        let mut marble = Marble::new(1, course);
        marble.step(course, game::FORWARD.into());
        let starting_ticks = marble.racer.ticks;
        let mut clock = SimulationClock::default();
        let mut steps = 0;
        for _ in 0..5 {
            let extra = clock.discarded_ticks(0.2, 0.1);
            marble.credit_elapsed(extra);
            clock.advance(0.1, DriveInput::default(), |input| {
                steps += 1;
                marble.step(course, input);
            });
        }
        assert!((59..=60).contains(&steps));
        assert!((119..=120).contains(&(marble.racer.ticks - starting_ticks)));
    }
}
