use std::cell::RefCell;
use std::rc::Rc;

use anyhow::Result;
use gtk4::glib;
use libadwaita as adw;
use libadwaita::prelude::*;
use tracing::info;

use crate::config::Config;
use crate::engine::Engine;
use crate::history::HistoryStore;
use crate::window;

pub const APP_ID: &str = "io.github.owwrs.Owwrs";

type Services = (Rc<Config>, Rc<Engine>, Rc<RefCell<HistoryStore>>);

pub fn run() -> glib::ExitCode {
    if let Err(error) = adw::init() {
        eprintln!("No se pudo inicializar libadwaita: {error}");
        return glib::ExitCode::FAILURE;
    }

    let (config, engine, history) = match services() {
        Ok(services) => services,
        Err(error) => {
            eprintln!("No se pudo iniciar Owwrs: {error:#}");
            return glib::ExitCode::FAILURE;
        }
    };

    let app = adw::Application::builder().application_id(APP_ID).build();

    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }

        let window = window::build(app, engine.clone(), history.clone(), config.clone());
        window.present();
    });

    info!("iniciando Owwrs");
    app.run()
}

fn services() -> Result<Services> {
    let config = Rc::new(Config::load()?);
    let engine = Rc::new(Engine::new(&config)?);

    let history_path = glib::user_data_dir().join("owwrs").join("history.db");
    let history = Rc::new(RefCell::new(HistoryStore::open(&history_path)?));

    if let Ok(entries) = history.borrow().recent(1) {
        info!("historial cargado ({} entrada(s) recientes)", entries.len());
    }

    Ok((config, engine, history))
}
