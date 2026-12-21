#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod hid;
mod model;
#[cfg(windows)]
mod paint;
mod protocol;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod view;
#[cfg(windows)]
fn main() {
    unsafe {
        if let Err(e) = app::start() {
            use windows_sys::{core::w, Win32::UI::WindowsAndMessaging::*};
            MessageBoxW(
                std::ptr::null_mut(),
                shell::wide(&e).as_ptr(),
                w!("Pulse"),
                MB_ICONERROR,
            );
            std::process::exit(1)
        }
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Pulse requires Windows 11 x64");
}
