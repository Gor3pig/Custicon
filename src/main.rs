use std::os::unix::process::CommandExt;
use std::process::Command;

use adw::prelude::*;
use custicon::app::App;
use custicon::{environment, i18n};
use gtk::glib;

fn share_host_metadata() {
    let Some(variables) = environment::host_metadata_variables() else {
        return;
    };
    let error = match std::env::current_exe() {
        Ok(program) => Command::new(program)
            .args(std::env::args_os().skip(1))
            .envs(variables)
            .envs(environment::launch_variables())
            .exec(),
        Err(error) => error,
    };
    glib::g_warning!("custicon", "the host metadata cannot be shared: {error}");
}

fn main() -> glib::ExitCode {
    share_host_metadata();
    if let Err(error) = i18n::init() {
        glib::g_warning!("custicon", "the translations cannot be loaded: {error}");
    }
    #[cfg(feature = "capture")]
    if std::env::args_os().any(|argument| argument == "--capture") {
        return custicon::capture::run();
    }
    App::new().application.run()
}
