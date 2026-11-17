mod app;
mod config;
mod engine;
mod history;
mod privacy;
mod url;
mod window;

use gtk4::glib;
use tracing_subscriber::EnvFilter;

fn main() -> glib::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("owwrs=info")),
        )
        .with_writer(std::io::stderr)
        .init();

    glib::set_application_name("Owwrs");
    glib::set_prgname(Some("owwrs"));

    app::run()
}
