use crate::{
    course::COURSES,
    game::Racer,
    menu::button,
    round::{NO_VOTE, Phase, RoundView},
    view::{MINT, MUTED, PANEL, TEXT, fitted_text, time_label},
};
use macroquad::prelude::*;

pub fn draw(round: RoundView, local: Racer, racers: &[Racer]) -> Option<u8> {
    let count = racers.iter().filter(|racer| racer.finished).count();
    let size = screen_width();
    if !round.can_vote(local) {
        if round.phase == Phase::Grace {
            let width = (size - 32.).clamp(0., 370.);
            let x = (size - width) / 2.;
            let y = screen_height() - 155.;
            draw_rectangle(x, y, width, 34., PANEL);
            fitted_text(
                &format!(
                    "Fin de carrera en {} s · {count}/{} en meta",
                    round.seconds,
                    racers.len()
                ),
                x + 12.,
                y + 22.,
                18.,
                width - 24.,
                TEXT,
            );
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
    draw_rectangle(x, y, width, height, PANEL);
    draw_rectangle(x, y, width, 3., MINT);
    fitted_text(
        "Vota el próximo circuito",
        x + 16.,
        baseline(35.),
        26. * scale,
        width - 32.,
        MINT,
    );

    let status = match round.phase {
        Phase::Racing => format!("{count}/{} en meta · Esperando a los demás", racers.len()),
        Phase::Grace => format!(
            "{count}/{} en meta · Fin de carrera en {} s",
            racers.len(),
            round.seconds
        ),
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
    let cursor = Vec2::from(mouse_position());
    let clicked = is_mouse_button_pressed(MouseButton::Left);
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
