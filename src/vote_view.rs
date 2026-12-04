use crate::{
    course::COURSES,
    game::Racer,
    menu::button,
    round::{NO_VOTE, Phase, RoundView},
    view::{MINT, MUTED, PANEL, TEXT, fitted_text, time_label},
};
use macroquad::prelude::*;

#[derive(Default)]
pub struct Spectator {
    minimized: bool,
    watching: Option<u8>,
    opened: Option<f64>,
}

impl Spectator {
    pub fn is_minimized(&self) -> bool {
        self.minimized
    }
    pub fn followed(&mut self, local: Racer, racers: &[Racer]) -> Option<Racer> {
        if !self.minimized && !local.eliminated() {
            return None;
        }
        let targets = || {
            racers
                .iter()
                .copied()
                .filter(|racer| !racer.retired() && racer.id != local.id)
        };
        let target = targets()
            .find(|racer| self.watching == Some(racer.id))
            .or_else(|| {
                targets()
                    .filter(|racer| racer.id > self.watching.unwrap_or(0))
                    .min_by_key(|racer| racer.id)
            })
            .or_else(|| targets().min_by_key(|racer| racer.id));
        self.watching = target.map(|racer| racer.id);
        target
    }

    fn cycle(&mut self, local: Racer, racers: &[Racer], next: bool) {
        let mut ids: Vec<_> = racers
            .iter()
            .filter(|racer| !racer.retired() && racer.id != local.id)
            .map(|racer| racer.id)
            .collect();
        ids.sort_unstable();
        if let Some(index) = ids.iter().position(|&id| Some(id) == self.watching) {
            let offset = if next { 1 } else { ids.len() - 1 };
            self.watching = Some(ids[(index + offset) % ids.len()]);
        }
    }
}

pub fn draw(
    round: RoundView,
    local: Racer,
    racers: &[Racer],
    spectator: &mut Spectator,
    reduced: bool,
) -> Option<u8> {
    let count = racers.iter().filter(|racer| racer.finished).count();
    let eliminated = racers.iter().filter(|racer| racer.eliminated()).count();
    let in_race = racers.len() - count - eliminated;
    let roster = format!(
        "{count} en meta · {eliminated} {} · {in_race} en pista",
        if eliminated == 1 {
            "eliminado"
        } else {
            "eliminados"
        }
    );
    let size = screen_width();
    if !round.can_vote(local) {
        if round.phase == Phase::Grace {
            let width = (size - 32.).clamp(0., 370.);
            let x = (size - width) / 2.;
            let y = screen_height() - 155.;
            draw_rectangle(x, y, width, 34., PANEL);
            fitted_text(
                &format!("Fin de carrera en {} s · {roster}", round.seconds),
                x + 12.,
                y + 22.,
                18.,
                width - 24.,
                TEXT,
            );
        }
        spectator.opened = None;
        return None;
    }

    let cursor = Vec2::from(mouse_position());
    let clicked = is_mouse_button_pressed(MouseButton::Left);
    let watching = racers
        .iter()
        .find(|racer| Some(racer.id) == spectator.watching);
    let players_left = racers
        .iter()
        .filter(|racer| !racer.retired() && racer.id != local.id)
        .count();
    let deadline = match round.phase {
        Phase::Racing => "Esperando a los demás".to_owned(),
        Phase::Grace => format!("Fin de carrera en {} s", round.seconds),
        Phase::Voting => format!("Cambio de circuito en {} s", round.seconds),
    };
    if spectator.minimized {
        let width = (size - 32.).clamp(0., 440.);
        let x = (size - width) / 2.;
        let y = screen_height() - 161.;
        draw_rectangle(x, y, width, 76., PANEL);
        let status = watching.map_or_else(
            || deadline.clone(),
            |racer| format!("Canica {} · {deadline}", racer.id),
        );
        fitted_text(&status, x + 12., y + 23., 17., width - 24., TEXT);
        let center = x + width / 2.;
        if button(
            Rect::new(center - width * 0.21, y + 35., width * 0.42, 30.),
            "Ver votación",
            true,
            cursor,
            clicked,
        ) {
            spectator.minimized = false;
            spectator.opened = None;
            crate::navigation::reset();
        }
        if players_left > 1 {
            if button(
                Rect::new(x + 7., y + 35., width * 0.25, 30.),
                "Anterior",
                false,
                cursor,
                clicked,
            ) {
                spectator.cycle(local, racers, false);
            }
            if button(
                Rect::new(x + width * 0.75 - 7., y + 35., width * 0.25, 30.),
                "Siguiente",
                false,
                cursor,
                clicked,
            ) {
                spectator.cycle(local, racers, true);
            }
        }
        return None;
    }

    let scale = (screen_height() / 610.).clamp(0.55, 1.);
    let width = (size - 26.).clamp(0., 594.);
    let height = 264. * scale;
    let x = (size - width) / 2.;
    let y = ((screen_height() - height) * 0.53).max(12.);
    let baseline = |at: f32| y + at * scale;
    let voted = round.ballots[usize::from(local.id) - 1];
    let ballots = racers
        .iter()
        .filter(|racer| round.ballots[usize::from(racer.id) - 1] != NO_VOTE)
        .count();
    let now = get_time();
    let start = *spectator.opened.get_or_insert(now);
    let progress = if reduced {
        1.
    } else {
        ((now - start) / 0.17).clamp(0., 1.) as f32
    };
    draw_rectangle(x, y + (1. - progress) * 8., width, height, PANEL);
    draw_rectangle(x, y, width, 3., MINT);
    fitted_text(
        "Vota el próximo circuito",
        x + 16.,
        baseline(35.),
        26. * scale,
        width * 0.67 - 20.,
        MINT,
    );

    let status = match round.phase {
        Phase::Racing | Phase::Grace => {
            format!("{roster} · {deadline}")
        }
        Phase::Voting => format!(
            "{ballots}/{} han votado · Cambio en {} s",
            racers.len(),
            round.seconds
        ),
    };
    fitted_text(
        &status,
        x + 16.,
        baseline(61.),
        18. * scale,
        width - 32.,
        TEXT,
    );
    if players_left > 0
        && button(
            Rect::new(
                x + width * 0.69,
                baseline(11.),
                width * 0.29 - 6.,
                32. * scale,
            ),
            "Espectar",
            false,
            cursor,
            clicked,
        )
    {
        spectator.minimized = true;
        crate::navigation::reset();
        return None;
    }
    let gap = 8.;
    let option_width = ((width - 32. - gap) / 2.).max(0.);
    let mut choice = None;
    for (index, course) in COURSES.iter().enumerate() {
        let rect = Rect::new(
            x + 16. + (option_width + gap) * (index % 2) as f32,
            baseline(77. + (index / 2) as f32 * 46.),
            option_width,
            38. * scale,
        );
        let suffix = if index == round.course {
            " · Repetir"
        } else {
            ""
        };
        let label = format!("{} · {}{}", course.name, round.votes(index), suffix);
        if button(rect, &label, voted == index as u8, cursor, clicked) {
            choice = Some(index as u8);
        }
    }
    let footer = if local.finished {
        format!("Tiempo · {}", time_label(local.ticks))
    } else if local.eliminated() {
        "Sin vidas · Carrera sin tiempo".to_owned()
    } else {
        "Se cerró la carrera. Ya puedes votar.".to_owned()
    };
    fitted_text(
        &footer,
        x + 16.,
        baseline(246.),
        17. * scale,
        width - 32.,
        MUTED,
    );
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_an_active_player_and_switches_when_the_target_finishes() {
        let local = Racer {
            id: 1,
            lives: Some(0),
            ..Racer::default()
        };
        let mut players = [
            local,
            Racer {
                id: 2,
                ..Racer::default()
            },
            Racer {
                id: 3,
                ..Racer::default()
            },
        ];
        let mut spectator = Spectator::default();
        assert_eq!(spectator.followed(local, &players).unwrap().id, 2);
        spectator.cycle(local, &players, true);
        assert_eq!(spectator.followed(local, &players).unwrap().id, 3);
        players[2].finished = true;
        assert_eq!(spectator.followed(local, &players).unwrap().id, 2);
        players[1].lives = Some(0);
        assert!(spectator.followed(local, &players).is_none());
    }
}
