#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() -> std::io::Result<()> {
    witchnotion::run_local()
}
