use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use tracing::warn;

use crate::config::{CookieMode, HistoryMode};
use crate::history::HistoryEntry;

use super::Ui;

impl Ui {
    pub(super) fn refresh_history_menu(self: &Rc<Self>) {
        while let Some(child) = self.history_list.first_child() {
            self.history_list.remove(&child);
        }

        let mode = self.history.borrow().mode();

        if mode == HistoryMode::Disabled {
            self.append_history_message("El historial está desactivado");
            return;
        }

        let entries = self.history.borrow().recent(8).unwrap_or_default();

        if entries.is_empty() {
            let message = if mode == HistoryMode::Session {
                "Sin historial en esta sesión"
            } else {
                "Sin historial todavía"
            };
            self.append_history_message(message);
            return;
        }

        for entry in entries {
            let button = history_button(&entry);
            let weak = Rc::downgrade(self);
            let target = entry.url.clone();
            button.connect_clicked(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.navigate(&target);
                    ui.popover.popdown();
                }
            });
            self.history_list.append(&button);
        }
    }

    pub(super) fn set_history_mode(self: &Rc<Self>, mode: HistoryMode) {
        let result = self.history.borrow_mut().set_mode(mode);
        if let Err(error) = result {
            warn!("no se pudo cambiar el modo del historial: {error}");
            self.sync_history_mode_buttons();
            return;
        }

        {
            let mut config = self.config.borrow_mut();
            config.history_mode = mode;
            if let Err(error) = config.save() {
                warn!("no se pudo guardar la configuración: {error}");
            }
        }

        self.refresh_history_menu();
    }

    pub(super) fn set_cookie_mode(self: &Rc<Self>, mode: CookieMode) {
        {
            let mut config = self.config.borrow_mut();
            config.cookie_mode = mode;
            if let Err(error) = config.save() {
                warn!("no se pudo guardar la configuración: {error}");
            }
        }

        self.engine.set_cookie_mode(mode);
        self.sync_cookie_mode_buttons();
        self.update_cookie_status();
    }

    pub(super) fn sync_cookie_mode_buttons(&self) {
        let mode = self.config.borrow().cookie_mode;
        self.cookie_persistent
            .set_active(mode == CookieMode::Persistent);
        self.cookie_session.set_active(mode == CookieMode::Session);
        self.cookie_disabled
            .set_active(mode == CookieMode::Disabled);
    }

    pub(super) fn update_cookie_status(&self) {
        let text = {
            let config = self.config.borrow();
            if config.private_mode {
                "Modo privado: cookies solo en esta sesión.".to_string()
            } else {
                match config.cookie_mode {
                    CookieMode::Persistent => {
                        "Cookies persistentes cifradas en disco.".to_string()
                    }
                    CookieMode::Session => "Las cookies se borran al cerrar Owwrs.".to_string(),
                    CookieMode::Disabled => "Todas las cookies están bloqueadas.".to_string(),
                }
            }
        };

        self.cookie_status.set_text(&text);
        self.cookie_status.set_visible(!text.is_empty());
    }

    pub(super) fn confirm_clear_cookies(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };

        let dialog = gtk::AlertDialog::builder()
            .modal(true)
            .message("¿Borrar todas las cookies?")
            .detail(
                "Se eliminarán las cookies de esta sesión y las guardadas cifradas. \
                 Esta acción no se puede deshacer.",
            )
            .buttons(["Cancelar", "Borrar"])
            .cancel_button(0)
            .default_button(0)
            .build();

        let weak = Rc::downgrade(self);
        dialog.choose(
            Some(&window),
            None::<&gtk::gio::Cancellable>,
            move |response| {
                if !matches!(response, Ok(1)) {
                    return;
                }

                let Some(ui) = weak.upgrade() else {
                    return;
                };
                let weak = Rc::downgrade(&ui);
                ui.engine.clear_cookies(move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.update_cookie_status();
                    }
                });
            },
        );
    }

    pub(super) fn confirm_clear_history(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };

        let dialog = gtk::AlertDialog::builder()
            .modal(true)
            .message("¿Borrar todo el historial?")
            .detail(
                "Se eliminarán las entradas guardadas y las de esta sesión. \
                 Esta acción no se puede deshacer.",
            )
            .buttons(["Cancelar", "Borrar"])
            .cancel_button(0)
            .default_button(0)
            .build();

        let weak = Rc::downgrade(self);
        dialog.choose(
            Some(&window),
            None::<&gtk::gio::Cancellable>,
            move |response| {
                if !matches!(response, Ok(1)) {
                    return;
                }

                let Some(ui) = weak.upgrade() else {
                    return;
                };

                if let Err(error) = ui.history.borrow().clear() {
                    warn!("no se pudo borrar el historial: {error}");
                }
                ui.refresh_history_menu();
            },
        );
    }

    fn append_history_message(&self, message: &str) {
        let label = gtk::Label::new(Some(message));
        label.add_css_class("owwrs-muted");
        label.set_margin_top(6);
        label.set_margin_bottom(6);
        self.history_list.append(&label);
    }

    fn sync_history_mode_buttons(&self) {
        let mode = self.history.borrow().mode();
        self.history_persistent
            .set_active(mode == HistoryMode::Persistent);
        self.history_session
            .set_active(mode == HistoryMode::Session);
        self.history_disabled
            .set_active(mode == HistoryMode::Disabled);
    }
}

fn history_button(entry: &HistoryEntry) -> gtk::Button {
    let title = if entry.title.is_empty() {
        &entry.url
    } else {
        &entry.title
    };

    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_max_width_chars(40);

    let button = gtk::Button::new();
    button.set_child(Some(&label));
    button.set_halign(gtk::Align::Fill);
    button.set_tooltip_text(Some(&entry.url));
    button.add_css_class("owwrs-history-item");
    button
}
