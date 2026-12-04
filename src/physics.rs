use crate::course::Platform;
use macroquad::math::{Vec3, vec3};
use std::ops::RangeInclusive;

pub const RADIUS: f32 = 0.46;
const EDGE_MARGIN: f32 = 0.12;
const CONTACT_SLOP: f32 = 0.01;
const SEAM_SLOP: f32 = 0.045;
const TIME_EPSILON: f32 = 0.00001;

pub struct Motion {
    pub position: Vec3,
    pub ground: Option<usize>,
    pub touched: Option<usize>,
}

pub fn support_height(pad: &Platform, distance: f32) -> f32 {
    pad.height(distance) + RADIUS * (1. + pad.grade().powi(2)).sqrt()
}

pub fn move_marble(platforms: &[Platform], from: Vec3, to: Vec3, ground: Option<usize>) -> Motion {
    if let Some(index) = ground
        && let Some(span) = footprint(&platforms[index], from, to)
    {
        return follow_surface(platforms, from, to, index, *span.end());
    }

    let hit = platforms.iter().enumerate().filter_map(|(index, pad)| {
        let span = footprint(pad, from, to)?;
        let old_clearance = from.y - support_height(pad, -from.z);
        let change = to.y - support_height(pad, -to.z) - old_clearance;
        let enter = *span.start();
        let leave = *span.end();
        if change >= 0.
            || old_clearance + enter * change < -CONTACT_SLOP
            || old_clearance + leave * change > 0.
        {
            return None;
        }
        let time = (-old_clearance / change).clamp(enter, leave);
        Some((index, time, leave))
    });
    if let Some((index, _, leave)) = hit.min_by(|a, b| a.1.total_cmp(&b.1)) {
        return follow_surface(platforms, from, to, index, leave);
    }
    Motion {
        position: to,
        ground: None,
        touched: None,
    }
}

fn follow_surface(
    platforms: &[Platform],
    from: Vec3,
    to: Vec3,
    mut index: usize,
    mut leave: f32,
) -> Motion {
    let first = index;
    while leave < 1. - TIME_EPSILON {
        // A connected surface must continue beyond this one and meet it at their seam.
        let continuation = platforms
            .iter()
            .enumerate()
            .filter_map(|(candidate, pad)| {
                let span = footprint(pad, from, to)?;
                if *span.start() > leave + TIME_EPSILON || *span.end() <= leave + TIME_EPSILON {
                    return None;
                }
                let distance = -from.lerp(to, leave).z;
                ((pad.height(distance) - platforms[index].height(distance)).abs() <= SEAM_SLOP)
                    .then_some((candidate, *span.end()))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));

        let Some((next, end)) = continuation else {
            break;
        };
        index = next;
        leave = end;
    }

    let edge = from.lerp(to, leave);
    // Keep the remaining horizontal motion when rolling off a lip. Free fall begins at lip height.
    Motion {
        position: vec3(to.x, support_height(&platforms[index], -edge.z), to.z),
        ground: (leave >= 1. - TIME_EPSILON).then_some(index),
        touched: Some(first),
    }
}

fn footprint(pad: &Platform, from: Vec3, to: Vec3) -> Option<RangeInclusive<f32>> {
    let distances = [-from.z, -to.z];
    let lateral = [
        from.x - pad.center_x(distances[0]),
        to.x - pad.center_x(distances[1]),
    ];
    let width = pad.half + EDGE_MARGIN;
    let (near, far) = clip_axis(distances, pad.from, pad.to)?;
    let (left, right) = clip_axis(lateral, -width, width)?;
    let enter = near.max(left).max(0.);
    let leave = far.min(right).min(1.);
    (enter <= leave).then_some(enter..=leave)
}

fn clip_axis([from, to]: [f32; 2], min: f32, max: f32) -> Option<(f32, f32)> {
    let change = to - from;
    if change.abs() < f32::EPSILON {
        return (min..=max).contains(&from).then_some((0., 1.));
    }
    let a = (min - from) / change;
    let b = (max - from) / change;
    Some((a.min(b), a.max(b)))
}

pub fn segment_distance_squared(from: Vec3, to: Vec3, point: Vec3) -> f32 {
    let delta = to - from;
    let length = delta.length_squared();
    if length <= f32::EPSILON {
        return from.distance_squared(point);
    }
    let t = ((point - from).dot(delta) / length).clamp(0., 1.);
    point.distance_squared(from + delta * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::COURSES;

    #[test]
    fn lands_at_speed_even_when_the_ramp_at_the_end_is_above_the_old_position() {
        let pads = COURSES[0].platforms;
        let old = vec3(0., 0.480, -7.01);
        let new = vec3(0.02, 0.470, -7.185);
        assert!(old.y + 0.001 < pads[1].height(-new.z) + RADIUS);
        let motion = move_marble(pads, old, new, None);
        assert_eq!(motion.ground, Some(1));
        assert_eq!(motion.position.y, support_height(&pads[1], -new.z));
    }

    #[test]
    fn detects_a_landing_before_the_marble_exits_the_footprint() {
        let pads = COURSES[0].platforms;
        let top = pads[4].height(43.) + RADIUS;
        let old = vec3(4., top + 0.023, -42.93);
        let new = vec3(4., top - 0.060, -43.09);
        let motion = move_marble(pads, old, new, None);
        assert_eq!(motion.touched, Some(4));
        assert_eq!(motion.position.y, top);
        assert_eq!(motion.ground, None);
    }

    #[test]
    fn follows_uphill_and_downhill_seams_in_both_directions() {
        for course in &COURSES {
            for pair in course.platforms.windows(2) {
                let [a, b] = pair else { unreachable!() };
                let s = a.to;
                let x = a.center_x(s);
                if s != b.from
                    || (x - b.center_x(s)).abs() > 0.001
                    || (a.height(s) - b.height(s)).abs() > 0.001
                {
                    continue;
                }
                let pads = [a, b];
                for (from, to, before, after) in
                    [(0, 1, s - 0.08, s + 0.08), (1, 0, s + 0.08, s - 0.08)]
                {
                    let old = vec3(x, support_height(pads[from], before), -before);
                    let new = vec3(x, old.y - 0.002, -after);
                    let motion = move_marble(pair, old, new, Some(from));
                    assert_eq!(motion.ground, Some(to), "{} at {}", course.name, s);
                    assert_eq!(motion.position.y, support_height(pads[to], after));
                }
            }
        }
    }

    #[test]
    fn preserves_real_gaps_and_does_not_snap_a_marble_from_below() {
        let pads = COURSES[0].platforms;
        let edge = move_marble(
            pads,
            vec3(0., 2.46, -24.96),
            vec3(0., 2.45, -25.10),
            Some(3),
        );
        assert_eq!(edge.ground, None);
        let below = move_marble(pads, vec3(0., 1.72, -35.), vec3(0., 1.64, -35.17), None);
        assert_eq!(below.ground, None);
        assert_eq!(below.touched, None);
    }
}
