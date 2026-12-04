use crate::{
    course::Course,
    game::Marble,
    view::{MINT, PANEL, TEXT, fitted_text, time_label},
};
use macroquad::prelude::*;
use std::{fs, path::PathBuf, time::Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Time {
    finish: u32,
    split: Option<u32>,
}

impl Time {
    fn parse(value: &str) -> Option<Self> {
        let (finish, split) = value.trim().split_once(' ')?;
        let time = Self {
            finish: finish.parse().ok()?,
            split: if split == "-" {
                None
            } else {
                Some(split.parse().ok()?)
            },
        };
        (time.finish > 0
            && time
                .split
                .is_none_or(|split| split > 0 && split < time.finish))
        .then_some(time)
    }
}

pub struct Records {
    path: Option<PathBuf>,
    best: Option<Time>,
    split: Option<u32>,
    delta: Option<i64>,
    finish_delta: Option<i64>,
    improved: bool,
    save_error: bool,
    recording: Vec<(u32, Vec3)>,
    ghost: Vec<(u32, Vec3)>,
    pub ghost_visible: bool,
    improved_at: Option<Instant>,
}

impl Records {
    pub fn load(course: &Course) -> Self {
        Self::load_from(crate::storage::data_file(course.record_file))
    }

    fn load_from(path: Option<PathBuf>) -> Self {
        let saved = path
            .as_ref()
            .filter(|path| fs::metadata(path).is_ok_and(|meta| meta.len() <= 2_000_000))
            .and_then(|path| fs::read_to_string(path).ok())
            .unwrap_or_default();
        let best = saved.lines().next().and_then(Time::parse);
        let ghost = best.map_or_else(Vec::new, |time| decode_ghost(&saved, time.finish));
        Self {
            path,
            best,
            split: None,
            delta: None,
            finish_delta: None,
            improved: false,
            save_error: false,
            recording: Vec::new(),
            ghost,
            ghost_visible: true,
            improved_at: None,
        }
    }

    pub fn observe(&mut self, marble: &Marble) {
        let racer = marble.racer;
        if racer.ticks == 0 {
            self.recording.clear();
            self.improved_at = None;
            self.split = None;
            self.delta = None;
            self.finish_delta = None;
            self.improved = false;
            self.save_error = false;
            return;
        }
        if self.recording.len() < 30_000
            && self
                .recording
                .last()
                .is_none_or(|(tick, _)| racer.ticks >= tick.saturating_add(4))
            && !racer.finished
        {
            self.recording.push((racer.ticks, racer.position));
        }
        if marble.checkpoint_reached() && self.split.is_none() {
            self.split = Some(racer.ticks);
            self.delta = self
                .best
                .and_then(|best| best.split)
                .map(|split| i64::from(racer.ticks) - i64::from(split));
        }
        if racer.finished && self.finish_delta.is_none() && !self.improved {
            self.finish_delta = self
                .best
                .map(|best| i64::from(racer.ticks) - i64::from(best.finish));
        }
        if racer.finished && self.best.is_none_or(|best| racer.ticks < best.finish) {
            let time = Time {
                finish: racer.ticks,
                split: self.split.filter(|&split| split < racer.ticks),
            };
            self.best = Some(time);
            if self.recording.len() < 30_000 {
                self.recording.push((racer.ticks, racer.position));
            }
            self.ghost.clone_from(&self.recording);
            self.improved_at = Some(Instant::now());
            self.improved = true;
            self.save_error = self.store(time).is_err();
        }
    }

    pub fn finish_summary(&self) -> String {
        let comparison = match self.finish_delta {
            Some(0) => "Igualaste tu récord".to_owned(),
            Some(delta) => format!(
                "{:.2} s {} que tu récord anterior",
                delta.unsigned_abs() as f64 / f64::from(crate::game::HZ),
                if delta < 0 {
                    "más rápido"
                } else {
                    "más lento"
                },
            ),
            None if self.improved => "Primer récord local".to_owned(),
            None => String::new(),
        };
        if self.save_error {
            self.finish_delta.map_or_else(
                || "Récord de sesión".to_owned(),
                |delta| {
                    format!(
                        "Récord de sesión · {:.2} s de mejora",
                        delta.unsigned_abs() as f64 / f64::from(crate::game::HZ)
                    )
                },
            )
        } else {
            comparison
        }
    }

    pub fn celebration(&self, reduced: bool) -> Option<f32> {
        let start = self.improved_at.filter(|_| !reduced)?;
        let alpha = 1. - start.elapsed().as_secs_f32() / 0.6;
        (alpha > 0.).then_some(alpha.min(1.))
    }

    fn store(&self, time: Time) -> std::io::Result<()> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| std::io::Error::other("Sin carpeta de datos"))?;
        fs::create_dir_all(path.parent().expect("record directory"))?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        use std::fmt::Write as _;
        let split = time
            .split
            .map_or_else(|| "-".to_owned(), |split| split.to_string());
        let mut content = format!("{} {split}\n", time.finish);
        for &(tick, position) in &self.ghost {
            writeln!(
                content,
                "{tick} {:.4} {:.4} {:.4}",
                position.x, position.y, position.z
            )
            .expect("formatting into a string cannot fail");
        }
        fs::write(&temp, content)?;
        fs::rename(temp, path)
    }

    pub fn ghost_at(&self, tick: u32) -> Option<Vec3> {
        if !self.ghost_visible || tick == 0 || self.improved || tick > self.ghost.last()?.0 {
            return None;
        }
        let index = self.ghost.partition_point(|(sample, _)| *sample <= tick);
        match (
            index.checked_sub(1).and_then(|i| self.ghost.get(i)),
            self.ghost.get(index),
        ) {
            (Some(&(a, from)), Some(&(b, to))) if from.distance_squared(to) < 9. => {
                Some(from.lerp(to, (tick - a) as f32 / (b - a) as f32))
            }
            (Some(&(_, position)), _) | (None, Some(&(_, position))) => Some(position),
            _ => None,
        }
    }

    pub fn draw(&self, after_hud: f32) {
        let y = after_hud.max(158.);
        if y + 74. > screen_height() - 73. {
            return;
        }
        let width = (screen_width() * 0.48).min(330.);
        draw_rectangle(16., y, width, 74., PANEL);
        let headline = match self.best {
            Some(best) if self.improved && self.save_error => {
                format!("Récord de sesión  {}", time_label(best.finish))
            }
            Some(best) if self.improved => format!("Nuevo récord  {}", time_label(best.finish)),
            Some(best) => format!("Récord local  {}", time_label(best.finish)),
            None => "Récord local pendiente".to_owned(),
        };
        fitted_text(&headline, 28., y + 23., 17., width - 24., MINT);
        if let Some(split) = self.split {
            let label = match self.delta {
                Some(delta) => format!(
                    "Parcial  {}{} s",
                    if delta < 0 { "−" } else { "+" },
                    format_args!(
                        "{:.2}",
                        delta.unsigned_abs() as f64 / f64::from(crate::game::HZ)
                    )
                ),
                None => format!("Parcial  {}", time_label(split)),
            };
            fitted_text(&label, 28., y + 44., 16., width - 24., TEXT);
        }
        if !self.ghost.is_empty() {
            fitted_text(
                if self.ghost_visible {
                    "G · Ocultar fantasma"
                } else {
                    "G · Mostrar fantasma"
                },
                28.,
                y + 64.,
                15.,
                width - 24.,
                TEXT,
            );
        }
    }
}

fn decode_ghost(saved: &str, finish: u32) -> Vec<(u32, Vec3)> {
    let mut samples = Vec::new();
    for line in saved.lines().skip(1).take(30_000) {
        let mut values = line.split_whitespace();
        let sample = (|| {
            let tick = values.next()?.parse::<u32>().ok()?;
            let position = vec3(
                values.next()?.parse().ok()?,
                values.next()?.parse().ok()?,
                values.next()?.parse().ok()?,
            );
            (tick > 0
                && tick <= finish
                && position.is_finite()
                && position.abs().max_element() < 1024.
                && samples.last().is_none_or(|(previous, _)| tick > *previous)
                && values.next().is_none())
            .then_some((tick, position))
        })();
        let Some(sample) = sample else {
            return Vec::new();
        };
        samples.push(sample);
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_saved_splits() {
        assert!(Time::parse("700 420\n").is_some());
        assert!(Time::parse("700 701").is_none());
        assert!(Time::parse("700 0").is_none());
        assert_eq!(Time::parse("700 -").unwrap().split, None);
        assert_eq!(decode_ghost("700 420\n1 0 2 3\n5 1 2 3", 700).len(), 2);
        assert!(decode_ghost("700 420\n2 NaN 0 0", 700).is_empty());
    }

    #[test]
    fn each_circuit_reloads_its_own_time_and_ghost() -> std::io::Result<()> {
        let folder = std::env::temp_dir().join(format!("marble-records-{}", std::process::id()));
        for (index, course) in crate::course::COURSES.iter().enumerate() {
            let path = folder.join(course.record_file);
            let mut records = Records::load_from(Some(path));
            let mut marble = Marble::new(1, course);
            marble.racer.ticks = 1 + index as u32;
            records.observe(&marble);
            marble.racer.ticks = 200 + index as u32;
            marble.racer.finished = true;
            records.observe(&marble);
            assert!(!records.save_error);
        }
        for (index, course) in crate::course::COURSES.iter().enumerate() {
            let reloaded = Records::load_from(Some(folder.join(course.record_file)));
            let finish = 200 + index as u32;
            assert_eq!(reloaded.best.unwrap().finish, finish);
            assert!(reloaded.ghost_at(finish).is_some());
        }
        std::fs::remove_dir_all(folder)
    }
}
