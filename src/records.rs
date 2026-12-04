use crate::{
    game::Marble,
    view::{MINT, PANEL, TEXT, fitted_text, time_label},
};
use macroquad::prelude::*;
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Time {
    finish: u32,
    split: u32,
}

impl Time {
    fn parse(value: &str) -> Option<Self> {
        let (finish, split) = value.trim().split_once(' ')?;
        let time = Self {
            finish: finish.parse().ok()?,
            split: split.parse().ok()?,
        };
        (time.split > 0 && time.split < time.finish).then_some(time)
    }
}

pub struct Records {
    path: Option<PathBuf>,
    best: Option<Time>,
    split: Option<u32>,
    delta: Option<i64>,
    improved: bool,
    save_error: bool,
}

impl Records {
    pub fn load() -> Self {
        let base = if cfg!(target_os = "windows") {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
                })
        };
        let path = base.map(|path| path.join("MarbleArenaRust").join("acueducto-v1.txt"));
        let best = path
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|value| Time::parse(&value));
        Self {
            path,
            best,
            split: None,
            delta: None,
            improved: false,
            save_error: false,
        }
    }

    pub fn observe(&mut self, marble: &Marble) {
        let racer = marble.racer;
        if racer.ticks == 0 {
            self.split = None;
            self.delta = None;
            self.improved = false;
            self.save_error = false;
            return;
        }
        if marble.checkpoint_reached() && self.split.is_none() {
            self.split = Some(racer.ticks);
            self.delta = self
                .best
                .map(|best| i64::from(racer.ticks) - i64::from(best.split));
        }
        if racer.finished
            && let Some(split) = self.split
            && self.best.is_none_or(|best| racer.ticks < best.finish)
        {
            let time = Time {
                finish: racer.ticks,
                split,
            };
            self.best = Some(time);
            self.improved = true;
            self.save_error = self.store(time).is_err();
        }
    }

    fn store(&self, time: Time) -> std::io::Result<()> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| std::io::Error::other("Sin carpeta de datos"))?;
        fs::create_dir_all(path.parent().expect("record directory"))?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, format!("{} {}\n", time.finish, time.split))?;
        fs::rename(temp, path)
    }

    pub fn draw(&self) {
        let width = (screen_width() * 0.48).min(330.);
        draw_rectangle(16., 158., width, 54., PANEL);
        let headline = match self.best {
            Some(best) if self.improved && self.save_error => {
                format!("Récord de sesión  {}", time_label(best.finish))
            }
            Some(best) if self.improved => format!("Nuevo récord  {}", time_label(best.finish)),
            Some(best) => format!("Récord local  {}", time_label(best.finish)),
            None => "Récord local pendiente".to_owned(),
        };
        fitted_text(&headline, 28., 181., 17., width - 24., MINT);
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
            fitted_text(&label, 28., 202., 16., width - 24., TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_saved_splits() {
        assert!(Time::parse("700 420\n").is_some());
        assert!(Time::parse("700 701").is_none());
        assert!(Time::parse("700 0").is_none());
    }
}
