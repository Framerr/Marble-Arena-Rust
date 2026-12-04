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
use game::{DriveInput, Marble};
use macroquad::prelude::*;
use menu::Menu;
use net::{Guest, Host, PORT};
use std::{
    io, thread,
    time::{Duration, Instant},
};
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
    input: DriveInput,
    last_update: Instant,
    hud: view::RaceHud,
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
        scene.star_guide = true;
        let records =
            matches!(session, Session::Solo(_)).then(|| records::Records::load(&COURSES[course]));
        Self {
            records,
            input: DriveInput::default(),
            last_update: Instant::now(),
            hud: view::RaceHud::default(),
            session,
            course,
            scene,
            clock: SimulationClock::default(),
            round_epoch: None,
            spectator: vote_view::Spectator::default(),
        }
    }

    fn read_input(&mut self) {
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
        self.input = DriveInput {
            buttons: controls(),
            heading: self.scene.camera.heading(),
        };
        self.clock.capture_actions(self.input.buttons);
        if is_key_pressed(KeyCode::G)
            && let Some(records) = &mut self.records
        {
            records.ghost_visible = !records.ghost_visible;
        }
    }

    fn update(&mut self, now: Instant) -> io::Result<()> {
        let elapsed = now.duration_since(self.last_update).as_secs_f64();
        self.last_update = now;
        let dt = elapsed.min(0.1);
        let lost_ticks = self.clock.discarded_ticks(elapsed, dt);
        let course = &COURSES[self.course];
        let input = self.input;
        match &mut self.session {
            Session::Solo(marble) => {
                marble.credit_elapsed(lost_ticks);
                self.clock.advance(dt, input, |input| {
                    marble.step(course, input);
                    if let Some(records) = &mut self.records {
                        records.observe(marble);
                    }
                });
            }
            Session::Host(host) => {
                host.poll()?;
                host.credit_elapsed(lost_ticks);
                host.set_camera(self.scene.camera.settings());
                self.clock.advance(dt, input, |input| host.step(input));
            }
            Session::Guest(guest) => {
                guest.camera = self.scene.camera.settings();
                guest.poll(DriveInput {
                    buttons: input.buttons | std::mem::take(&mut self.clock.pending),
                    ..input
                })?;
            }
        }

        Ok(())
    }

    fn draw(&mut self, dt: f32) -> io::Result<()> {
        let (mut racers, id, mode, round) = match &self.session {
            Session::Solo(marble) => (vec![marble.racer], 1, "Entrenamiento".to_owned(), None),
            Session::Host(host) => (
                host.racers().collect(),
                1,
                format!("Anfitrión · TCP {PORT}"),
                Some(host.round()),
            ),
            Session::Guest(guest) => (
                guest.racers.clone(),
                guest.identity.map_or(0, |(id, _)| id),
                "Partida en red".to_owned(),
                guest.round,
            ),
        };
        let sync = matches!(self.session, Session::Guest(_));

        if let Some(round) = round {
            if round.course != self.course
                || self.round_epoch.is_some_and(|epoch| epoch != round.epoch)
            {
                self.course = round.course;
                self.scene.change_course(&COURSES[self.course]);
                self.spectator = vote_view::Spectator::default();
                self.hud = view::RaceHud::default();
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
                self.scene.ghost = records.ghost_at(local.ticks);
            }
            self.scene.draw(course, &racers, local, dt, sync, watch);
            let after_hud = view::hud(
                course,
                local,
                &racers,
                &mode,
                self.scene.camera.mode,
                (voting && !self.spectator.is_minimized(), round.is_none()),
                (watch, self.scene.star_pulse(), &mut self.hud),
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
                records.draw(after_hud);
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
    remainder: f64,
    pending: u8,
    discarded: f64,
}

impl SimulationClock {
    fn discarded_ticks(&mut self, elapsed: f64, simulated: f64) -> u32 {
        self.discarded += (elapsed - simulated) * f64::from(game::HZ);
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

    fn advance(&mut self, elapsed: f64, input: DriveInput, mut step: impl FnMut(DriveInput)) {
        self.remainder += elapsed * f64::from(game::HZ);
        while self.remainder >= 1. - 1e-9 {
            step(DriveInput {
                buttons: input.buttons | std::mem::take(&mut self.pending),
                ..input
            });
            self.remainder = (self.remainder - 1.).max(0.);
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
    let geometry = storage::WindowGeometry::load().unwrap_or_default();
    let mut conf = Conf {
        window_title: "Marble Arena Rust".to_owned(),
        window_width: geometry.width,
        window_height: geometry.height,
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
    let mut last_draw = Instant::now();
    loop {
        if is_quit_requested() {
            break;
        }
        if is_key_pressed(KeyCode::F11)
            || (navigation::alt_down() && is_key_pressed(KeyCode::Enter))
        {
            menu.toggle_fullscreen();
        }
        if play.is_some() && is_key_pressed(KeyCode::Escape) {
            navigation::reset();
            play = None;
        }
        if let Some(session) = &mut play {
            session.read_input();
        }
        let deadline = menu.frame_interval().map(|interval| last_draw + interval);
        let now = update_until(deadline, &mut play, &mut menu);
        let dt = now.duration_since(last_draw).as_secs_f32().min(0.1);
        last_draw = now;
        if let Some(session) = &mut play {
            let result = session.draw(dt);
            clear_input_queue();
            menu.camera = session.scene.camera.mode;
            if let Err(error) = result {
                menu.connection_closed(error);
                play = None;
            }
        } else if let Some(session) = menu.frame(dt) {
            play = Some(session);
        }
        next_frame().await;
    }
}

// Macroquad presents once per next_frame. Keep stepping the race while waiting
// for the next presentation, and use the same accumulator when a swap blocks.
fn update_until(deadline: Option<Instant>, play: &mut Option<Play>, menu: &mut Menu) -> Instant {
    loop {
        let now = Instant::now();
        if let Some(session) = play
            && let Err(error) = session.update(now)
        {
            menu.connection_closed(error);
            *play = None;
        }
        let Some(deadline) = deadline.filter(|&deadline| deadline > now) else {
            return now;
        };
        let wake = if let Some(session) = play {
            let until_step = ((1. - session.clock.remainder) / f64::from(game::HZ)).max(0.000_1);
            deadline.min(now + Duration::from_secs_f64(until_step))
        } else {
            deadline
        };
        thread::sleep(wake.saturating_duration_since(Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_rates_do_not_change_simulation_ticks() {
        let course = &COURSES[0];
        let mut reference = None;
        for fps in [30, 60, 120, 144, 240, 1_000] {
            let mut marble = Marble::new(1, course);
            let mut clock = SimulationClock::default();
            let mut previous = 0.0;
            let mut steps = 0;
            for frame in 1..=fps {
                let elapsed = f64::from(frame) / f64::from(fps);
                clock.advance(elapsed - previous, game::FORWARD.into(), |input| {
                    marble.step(course, input);
                    steps += 1;
                });
                previous = elapsed;
            }
            assert_eq!(steps, game::HZ);
            assert_eq!(marble.racer.ticks, game::HZ);
            assert_eq!(
                *reference.get_or_insert(marble.racer.position),
                marble.racer.position
            );
        }
    }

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
