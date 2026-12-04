use crate::course::Platform;
use macroquad::math::{Vec3, Vec3Swizzles};

pub const RADIUS: f32 = 0.46;
const SKIN: f32 = 0.0003;
const MIN_TRAVEL: f32 = 0.000001;
const FACES: [[usize; 4]; 6] = [
    [0, 1, 2, 3],
    [7, 6, 5, 4],
    [1, 0, 4, 5],
    [2, 1, 5, 6],
    [3, 2, 6, 7],
    [0, 3, 7, 4],
];

pub struct Motion {
    pub position: Vec3,
    pub velocity_step: Vec3,
    pub ground: Option<usize>,
}

#[derive(Clone, Copy)]
struct Hit {
    platform: usize,
    time: f32,
    normal: Vec3,
    clearance: f32,
}

pub fn support_height(pad: &Platform, distance: f32) -> f32 {
    pad.height(distance) + RADIUS * (1. + pad.grade().powi(2)).sqrt()
}

pub fn move_marble(
    platforms: &[Platform],
    from: Vec3,
    to: Vec3,
    previous_ground: Option<usize>,
) -> Motion {
    let mut position = from;
    let mut remaining = to - from;
    let mut velocity_step = remaining;
    let mut ground = None;
    for _ in 0..6 {
        let Some(hit) = first_hit(platforms, position, remaining) else {
            position += remaining;
            break;
        };
        position += remaining * hit.time + hit.normal * (SKIN - hit.clearance).max(0.);
        remaining *= 1. - hit.time;
        remaining -= hit.normal * remaining.dot(hit.normal).min(0.);
        velocity_step -= hit.normal * velocity_step.dot(hit.normal).min(0.);
        if is_floor(platforms, position, hit) {
            ground = Some(hit.platform);
        }
    }

    // Recheck the final position, so a collision earlier in this step cannot keep a marble
    // grounded after it has moved beyond the platform. Follow descending seams with a short probe.
    let probe = if previous_ground.is_some() && velocity_step.y <= SKIN {
        (to - from).xz().length() * 0.43 + 0.007
    } else {
        SKIN * 4.
    };
    let down = Vec3::NEG_Y * probe;
    ground = first_hit(platforms, position, down)
        .filter(|&hit| is_floor(platforms, position + down * hit.time, hit))
        .map(|hit| {
            position += down * hit.time;
            hit.platform
        })
        .or_else(|| {
            ground.filter(|&index| {
                platforms[index].contains(position, 0.)
                    && (position.y - support_height(&platforms[index], -position.z)).abs()
                        <= SKIN * 4.
            })
        });
    Motion {
        position,
        velocity_step,
        ground,
    }
}

fn is_floor(platforms: &[Platform], position: Vec3, hit: Hit) -> bool {
    let pad = &platforms[hit.platform];
    // Rounded edges still collide with the marble, but do not grant traction off the surface.
    hit.normal.y > 0.55 && pad.contains(position, SKIN)
}

fn first_hit(platforms: &[Platform], origin: Vec3, travel: Vec3) -> Option<Hit> {
    if travel.length_squared() < MIN_TRAVEL * MIN_TRAVEL {
        return None;
    }
    let end = origin + travel;
    let size = Vec3::splat(RADIUS + SKIN);
    let sweep_min = origin.min(end) - size;
    let sweep_max = origin.max(end) + size;
    platforms
        .iter()
        .enumerate()
        .filter_map(|(platform, pad)| {
            let corners = pad.corners();
            let min = corners.iter().copied().reduce(Vec3::min)?;
            let max = corners.iter().copied().reduce(Vec3::max)?;
            if min.cmpgt(sweep_max).any() || max.cmplt(sweep_min).any() {
                return None;
            }
            let faces = platform_faces(corners);
            let mut time = 0.;
            // The closest point supplies a separating plane. Advance only as far as
            // the sphere can travel before hitting that plane, then recompute it.
            for _ in 0..20 {
                let (distance, normal) = closest_surface(&faces, origin + travel * time);
                let clearance = distance - RADIUS;
                let closing = -travel.dot(normal);
                if closing <= MIN_TRAVEL {
                    return None;
                }
                if clearance <= SKIN {
                    return Some(Hit {
                        platform,
                        time,
                        normal,
                        clearance,
                    });
                }
                time += (clearance - SKIN * 0.5) / closing;
                if time > 1. {
                    return None;
                }
            }
            None
        })
        .min_by(|a, b| a.time.total_cmp(&b.time))
}

fn platform_faces(corners: [Vec3; 8]) -> [([Vec3; 4], Vec3); 6] {
    FACES.map(|indices| {
        let points = indices.map(|i| corners[i]);
        let normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize();
        (points, normal)
    })
}

fn closest_surface(faces: &[([Vec3; 4], Vec3); 6], point: Vec3) -> (f32, Vec3) {
    let mut inside = true;
    let mut nearest_plane = (f32::NEG_INFINITY, Vec3::Y);
    let mut closest = Vec3::ZERO;
    let mut best = f32::INFINITY;
    for &(vertices, normal) in faces {
        let distance = (point - vertices[0]).dot(normal);
        inside &= distance <= 0.;
        if distance > nearest_plane.0 {
            nearest_plane = (distance, normal);
        }
        let projected = point - normal * distance;
        let sides = (0..4).map(|i| (vertices[i], vertices[(i + 1) % 4]));
        let candidate = if sides
            .clone()
            .all(|(a, b)| (b - a).cross(projected - a).dot(normal) >= 0.)
        {
            projected
        } else {
            sides
                .map(|(a, b)| closest_on_segment(a, b, point))
                .min_by(|a, b| {
                    a.distance_squared(point)
                        .total_cmp(&b.distance_squared(point))
                })
                .expect("a quadrilateral has four edges")
        };
        let squared = point.distance_squared(candidate);
        if squared < best {
            best = squared;
            closest = candidate;
        }
    }
    if inside {
        nearest_plane
    } else {
        let distance = best.sqrt();
        (distance, (point - closest) / distance.max(MIN_TRAVEL))
    }
}

fn closest_on_segment(from: Vec3, to: Vec3, point: Vec3) -> Vec3 {
    let delta = to - from;
    let t = ((point - from).dot(delta) / delta.length_squared()).clamp(0., 1.);
    from + delta * t
}

pub fn segment_distance_squared(from: Vec3, to: Vec3, point: Vec3) -> f32 {
    if from == to {
        return from.distance_squared(point);
    }
    point.distance_squared(closest_on_segment(from, to, point))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        course::{COURSES, PLATFORM_DEPTH},
        game::{FORWARD, Marble},
    };
    use macroquad::math::vec3;

    #[test]
    fn a_fast_marble_hits_the_visible_front_instead_of_entering_the_platform() {
        let pad = &COURSES[0].platforms[4..5];
        let front = pad[0].point_at(pad[0].from);
        let from = front + vec3(0., -PLATFORM_DEPTH * 0.5, 1.2);
        let motion = move_marble(pad, from, from - Vec3::Z * 2.4, None);
        assert!(
            (motion.position.z - front.z - RADIUS).abs() < 0.002,
            "{:?}",
            motion.position
        );
        assert!(motion.velocity_step.z.abs() < 0.001);
        assert!(motion.ground.is_none());
    }

    #[test]
    fn side_and_underside_stop_the_marble_but_open_air_does_not() {
        let pads = &COURSES[0].platforms[4..5];
        let pad = &pads[0];
        let center = pad.point_at(35.);
        let wall = center + Vec3::X * pad.half;
        let side = wall + vec3(1., -0.3, 0.);
        let motion = move_marble(pads, side, side - Vec3::X * 2., None);
        assert!((motion.position.x - wall.x - RADIUS).abs() < 0.002);
        let below = center - Vec3::Y * 2.;
        let motion = move_marble(pads, below, center, None);
        assert!((motion.position.y - center.y + PLATFORM_DEPTH + RADIUS).abs() < 0.002);
        let outside = wall + Vec3::X * (RADIUS + 0.03);
        let target = outside - Vec3::Y * 3.;
        let motion = move_marble(pads, outside, target, None);
        assert_eq!(motion.position, target);
        assert_eq!(motion.ground, None);
    }

    #[test]
    fn fast_landing_keeps_the_marble_above_the_ramp() {
        let pad = &COURSES[0].platforms[1..2];
        let old = vec3(0., 0.500, -7.01);
        let new = vec3(0.02, 0.470, -7.185);
        let motion = move_marble(pad, old, new, None);
        assert_eq!(motion.ground, Some(0));
        assert!(motion.position.y + 0.001 >= support_height(&pad[0], -motion.position.z));
    }

    #[test]
    fn holding_forward_never_enters_a_platform_on_any_course() {
        for course in &COURSES {
            let mut marble = Marble::new(1, course);
            let faces: Vec<_> = course
                .platforms
                .iter()
                .map(|pad| platform_faces(pad.corners()))
                .collect();
            for frame in 0..1500 {
                marble.step(course, FORWARD.into());
                let point = marble.racer.position;
                for (index, faces) in faces.iter().enumerate() {
                    let distance = closest_surface(faces, point).0;
                    assert!(
                        distance + 0.003 >= RADIUS,
                        "{} at frame {frame}, platform {index}: {point:?} ({distance})",
                        course.name
                    );
                }
            }
        }
    }
}
