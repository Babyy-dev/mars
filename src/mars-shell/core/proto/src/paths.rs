use std::path::PathBuf;

#[must_use]
pub fn runtime_dir() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(format!("/run/user/{}", my_uid())),
    }
}

#[must_use]
pub fn live_dir() -> PathBuf {
    match std::env::var_os("MARS_CORE_DIR") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => runtime_dir().join("mars"),
    }
}

#[must_use]
pub fn dev_dir() -> PathBuf {
    runtime_dir().join("mars-dev")
}

pub const SOCKET: &str = "core.sock";

fn my_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").map_or(0, |metadata| metadata.uid())
}
