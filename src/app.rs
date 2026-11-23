use std::cell::RefCell;
use std::rc::Rc;

use anyhow::Result;
use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use tracing::info;

use crate::config::Config;
use crate::engine::Engine;
use crate::history::HistoryStore;
use crate::ui;

pub const APP_ID: &str = "io.github.owwrs.Owwrs";

type Services = (Rc<RefCell<Config>>, Rc<Engine>, Rc<RefCell<HistoryStore>>);

pub fn run() -> glib::ExitCode {
    let (config, engine, history) = match services() {
        Ok(services) => services,
        Err(error) => {
            eprintln!("No se pudo iniciar Owwrs: {error:#}");
            return glib::ExitCode::FAILURE;
        }
    };

    let app = gtk::Application::builder().application_id(APP_ID).build();

    app.connect_startup(|_| load_styles());

    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }

        let window = ui::build(app, engine.clone(), history.clone(), config.clone());
        window.present();
        engine.restore_cookies(|| {});
    });

    info!("iniciando Owwrs");
    app.run()
}

fn load_styles() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("../assets/style.css"));

    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn services() -> Result<Services> {
    let config = Rc::new(RefCell::new(Config::load()?));
    let engine = Rc::new(Engine::new(&config.borrow())?);

    let history_path = glib::user_data_dir().join("owwrs").join("history.db");
    let history_mode = config.borrow().history_mode;
    let history = Rc::new(RefCell::new(HistoryStore::open(
        &history_path,
        history_mode,
    )?));

    if let Ok(entries) = history.borrow().recent(1) {
        info!("historial cargado ({} entrada(s) recientes)", entries.len());
    }

    Ok((config, engine, history))
}
