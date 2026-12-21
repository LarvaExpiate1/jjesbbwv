#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]
#[cfg(windows)]
mod hid;
mod model;
#[cfg(windows)]
mod paint;
mod protocol;
#[cfg(windows)]
mod view;
fn main() {}
