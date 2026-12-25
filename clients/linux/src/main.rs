//! The Linux client. It draws what `krit-core` returns and holds no rules of its own.

mod account;
mod critique;
mod fixes;
mod reference;
mod widgets;
mod window;

use adw::prelude::*;

const APP_ID: &str = "io.github.philiplus.GhKrit";

fn main() -> gtk::glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).flags(gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    app.connect_startup(|_| widgets::load_css());
    // `gh-krit-app owner/repo` or `gh-krit-app .` opens straight on a critique.
    app.connect_command_line(|app, cmd| {
        let target = cmd.arguments().get(1).map(|a| a.to_string_lossy().into_owned());
        let target = target.map(|t| match (t.starts_with('.'), cmd.cwd()) {
            (true, Some(cwd)) => cwd.join(t).to_string_lossy().into_owned(),
            _ => t,
        });
        window::open(app, target);
        gtk::glib::ExitCode::SUCCESS
    });
    app.run()
}
