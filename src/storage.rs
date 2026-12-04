use std::{env, fs, io, path::PathBuf};

pub fn data_file(name: &str) -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        env::var_os("XDG_DATA_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    };
    base.map(|path| path.join("MarbleArenaRust").join(name))
}

pub fn reduced_motion() -> bool {
    load_toggle("reduced-motion.txt").unwrap_or(false)
}

pub fn save_reduced_motion(enabled: bool) -> io::Result<()> {
    save_toggle("reduced-motion.txt", enabled)
}

#[derive(Clone, Copy)]
pub struct WindowGeometry {
    pub width: i32,
    pub height: i32,
    pub position: Option<(i32, i32)>,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        let (width, height) = crate::DEFAULT_WINDOW_SIZE;
        Self {
            width,
            height,
            position: None,
        }
    }
}

impl WindowGeometry {
    pub fn load() -> Option<Self> {
        let text = fs::read_to_string(data_file("window-geometry.txt")?).ok()?;
        let mut parts = text.split_whitespace();
        let width: i32 = parts.next()?.parse().ok()?;
        let height: i32 = parts.next()?.parse().ok()?;
        let position = match (parts.next(), parts.next()) {
            (Some(x), Some(y)) => Some((x.parse().ok()?, y.parse().ok()?)),
            (None, None) => None,
            _ => return None,
        };
        (width > 0 && height > 0 && parts.next().is_none()).then_some(Self {
            width,
            height,
            position,
        })
    }

    pub fn save(self) -> io::Result<()> {
        let mut text = format!("{} {}", self.width, self.height);
        if let Some((x, y)) = self.position {
            use std::fmt::Write as _;
            write!(text, " {x} {y}").expect("writing to a string cannot fail");
        }
        save_setting("window-geometry.txt", &text)
    }
}

pub fn fullscreen() -> bool {
    load_toggle("fullscreen.txt").unwrap_or(false)
}

pub fn save_fullscreen(enabled: bool) -> io::Result<()> {
    save_toggle("fullscreen.txt", enabled)
}

pub fn vsync() -> bool {
    load_toggle("vsync.txt").unwrap_or(false)
}

pub fn save_vsync(enabled: bool) -> io::Result<()> {
    save_toggle("vsync.txt", enabled)
}

pub const FPS_LIMITS: [u16; 6] = [30, 60, 120, 144, 240, 0];

pub fn fps_limit() -> u16 {
    data_file("fps-limit.txt")
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|value| value.trim().parse().ok())
        .filter(|value| FPS_LIMITS.contains(value))
        .unwrap_or(60)
}

pub fn save_fps_limit(limit: u16) -> io::Result<()> {
    save_setting("fps-limit.txt", &format!("{limit}\n"))
}

fn load_toggle(name: &str) -> Option<bool> {
    let value = fs::read_to_string(data_file(name)?).ok()?;
    match value.trim() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

fn save_toggle(name: &str, enabled: bool) -> io::Result<()> {
    save_setting(name, if enabled { "1\n" } else { "0\n" })
}

fn save_setting(name: &str, value: &str) -> io::Result<()> {
    let path = data_file(name).ok_or_else(|| io::Error::other("Sin carpeta de datos"))?;
    fs::create_dir_all(path.parent().expect("settings directory"))?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, value)?;
    fs::rename(temp, path)
}
