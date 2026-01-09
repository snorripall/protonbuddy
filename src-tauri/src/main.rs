// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(e) = protonbuddy_lib::run() {
        eprintln!("Error running ProtonBuddy: {}", e);
        std::process::exit(1);
    }
}
