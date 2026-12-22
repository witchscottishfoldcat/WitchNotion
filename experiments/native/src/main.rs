#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[cfg(not(feature = "local"))]
use witchui::{Limits, Window, run_windows};
#[cfg(not(feature = "local"))]
fn main() -> std::io::Result<()> {
    run_windows(
        Window::new("WitchNotion · WitchUI 0.9", 1040., 817.).minimum(740., 520.),
        Limits::default(),
        |_| witch_native::host::Editor::default(),
    )
}

#[cfg(feature = "local")]
fn main() -> std::io::Result<()> {
    witch_native::run_local()
}
