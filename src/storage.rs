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
    data_file("reduced-motion.txt")
        .and_then(|path| fs::read_to_string(path).ok())
        .is_some_and(|value| value.trim() == "1")
}

pub fn save_reduced_motion(enabled: bool) -> io::Result<()> {
    let path =
        data_file("reduced-motion.txt").ok_or_else(|| io::Error::other("Sin carpeta de datos"))?;
    fs::create_dir_all(path.parent().expect("settings directory"))?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, if enabled { "1\n" } else { "0\n" })?;
    fs::rename(temp, path)
}
