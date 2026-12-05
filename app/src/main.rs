#![cfg(feature = "gpui-app")]

mod ui;

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if protonbuddy_lib::launch_wrapper::should_act_as_steam_wrapper(&args) {
        protonbuddy_lib::logging::init();
        if let Err(err) = protonbuddy_lib::launch_wrapper::run_as_wrapper(&args[1..]) {
            eprintln!("protonbuddy launch wrapper: {err}");
            std::process::exit(1);
        }
        // run_as_wrapper only returns on failure.
        std::process::exit(1);
    }

    ui::app::run();
}
