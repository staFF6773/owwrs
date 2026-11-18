mod app;
mod compat;
mod config;
mod engine;
mod history;
mod ui;
mod url;

use gtk4::glib;
use tracing_subscriber::EnvFilter;

fn main() -> glib::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("owwrs=info")),
        )
        .with_writer(std::io::stderr)
        .init();

    compat::apply();

    glib::set_application_name("Owwrs");
    glib::set_prgname(Some("owwrs"));

    app::run()
}
