use macroquad::prelude::*;
use std::cell::RefCell;

#[derive(Default)]
struct Focus {
    current: Vec<Rect>,
    selected: usize,
    enter: bool,
    active: bool,
}

thread_local! {
    static FOCUS: RefCell<Focus> = RefCell::new(Focus::default());
}

pub fn reset() {
    reset_to(0);
}

pub fn reset_to(selected: usize) {
    FOCUS.with(|focus| {
        *focus.borrow_mut() = Focus {
            selected,
            ..Focus::default()
        };
    });
}

pub fn alt_down() -> bool {
    is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt)
}

pub fn enter_pressed() -> bool {
    !alt_down() && is_key_pressed(KeyCode::Enter)
}

pub fn begin(enter: bool) {
    FOCUS.with(|focus| {
        let mut focus = focus.borrow_mut();
        let direction = vec2(
            f32::from(is_key_pressed(KeyCode::Right)) - f32::from(is_key_pressed(KeyCode::Left)),
            f32::from(is_key_pressed(KeyCode::Down)) - f32::from(is_key_pressed(KeyCode::Up)),
        );
        if direction != Vec2::ZERO
            && let Some(origin) = focus.current.get(focus.selected)
        {
            let origin = origin.center();
            if let Some((index, _)) = focus
                .current
                .iter()
                .enumerate()
                .filter_map(|(index, rect)| {
                    let delta = rect.center() - origin;
                    let forward = delta.dot(direction);
                    (forward > 2.)
                        .then_some((index, forward + delta.perp_dot(direction).abs() * 2.))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
            {
                focus.selected = index;
            }
        }
        focus.current.clear();
        focus.enter = enter && enter_pressed();
        focus.active = true;
    });
}

pub fn end() {
    FOCUS.with(|focus| focus.borrow_mut().active = false);
}

pub fn button(rect: Rect, clicked: bool) -> (bool, bool) {
    FOCUS.with(|focus| {
        let mut focus = focus.borrow_mut();
        if !focus.active {
            return (false, false);
        }
        let index = focus.current.len();
        focus.current.push(rect);
        if clicked {
            focus.selected = index;
        }
        let selected = focus.selected == index;
        (selected, selected && focus.enter && !clicked)
    })
}
