use std::cell::Cell;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use webkit6::prelude::*;

use crate::engine::Guard;

use super::error_page::error_page;
use super::{Tab, Ui};

impl Ui {
    pub(crate) fn add_tab(self: &Rc<Self>, initial: Option<&str>) {
        let redirects = Rc::new(Guard::new(Rc::clone(&self.redirects_enabled)));
        let webview = self.engine.create_webview(self, &redirects);
        self.attach_view(webview.clone(), redirects);
        self.select_tab(&webview);
        self.attach_context_menu(&webview);

        let homepage = self.config.borrow().homepage.clone();
        let target = initial.unwrap_or(&homepage);
        if target.trim().is_empty() || target == "about:blank" {
            self.entry.grab_focus();
            self.open_new_tab(&webview);
        } else {
            webview.load_uri(target);
        }
        self.sync();
    }

    /// Conecta una vista como pestaña y la activa.
    pub(crate) fn attach_view(
        self: &Rc<Self>,
        webview: webkit6::WebView,
        redirects: Rc<Guard>,
    ) {
        let error_page_loading = Rc::new(Cell::new(false));
        let id = self.next_id.get();
        self.next_id.set(id + 1);

        let title_label = gtk::Label::new(Some("Nueva pestaña"));
        title_label.add_css_class("owwrs-tab-title");
        title_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title_label.set_max_width_chars(28);
        title_label.set_xalign(0.0);

        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.add_css_class("owwrs-tab-close");
        close.set_focus_on_click(false);
        close.set_tooltip_text(Some("Cerrar pestaña"));

        let container = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        container.add_css_class("owwrs-tab");
        container.append(&title_label);
        container.append(&close);

        let gesture = gtk::GestureClick::new();
        gesture.set_button(1);
        {
            let webview = webview.clone();
            let weak = Rc::downgrade(self);
            gesture.connect_released(move |gesture, _, _, _| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                if let Some(ui) = weak.upgrade() {
                    ui.select_tab(&webview);
                }
            });
        }
        container.add_controller(gesture);

        {
            let webview = webview.clone();
            let weak = Rc::downgrade(self);
            close.connect_clicked(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.close_tab(&webview);
                }
            });
        }

        let previous = self.tabs.borrow().last().map(|tab| tab.container.clone());
        self.tab_box
            .insert_child_after(&container, previous.as_ref());
        self.stack.add_named(&webview, Some(&format!("tab-{id}")));
        self.tabs.borrow_mut().push(Tab {
            webview: webview.clone(),
            container,
            redirects: Rc::clone(&redirects),
        });

        {
            let weak_label = title_label.downgrade();
            let weak = Rc::downgrade(self);
            webview.connect_title_notify(move |webview| {
                let title = webview
                    .title()
                    .map(|title| title.to_string())
                    .unwrap_or_default();
                let title = if title.is_empty() {
                    "Nueva pestaña".to_string()
                } else {
                    title
                };
                if let Some(label) = weak_label.upgrade() {
                    label.set_text(&title);
                }
                if let Some(ui) = weak.upgrade() {
                    ui.sync();
                }
            });
        }

        {
            let weak = Rc::downgrade(self);
            webview.connect_uri_notify(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.sync();
                }
            });
        }

        {
            let weak = Rc::downgrade(self);
            let redirects = Rc::clone(&redirects);
            let error_page_loading = Rc::clone(&error_page_loading);
            webview.connect_load_changed(move |webview, event| {
                if let Some(ui) = weak.upgrade() {
                    if event == webkit6::LoadEvent::Finished {
                        if error_page_loading.replace(false) {
                            ui.sync();
                            return;
                        }
                        ui.record_history(webview);
                        redirects.document_loaded(webview);
                    }
                    ui.sync();
                }
            });
        }

        {
            let weak = Rc::downgrade(self);
            webview.connect_estimated_load_progress_notify(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.sync();
                }
            });
        }

        {
            let weak = Rc::downgrade(self);
            let error_page_loading = Rc::clone(&error_page_loading);
            webview.connect_load_failed(move |webview, event, failing_uri, error| {
                // Fase de carga interrumpida por una redirección descartada: el
                // diálogo de permiso decide y no hay que mostrar un error.
                let cancelled = error.matches(webkit6::NetworkError::Cancelled);
                if cancelled
                    && (event == webkit6::LoadEvent::Started
                        || event == webkit6::LoadEvent::Redirected)
                {
                    tracing::info!("redirección descartada hacia {failing_uri:?}");
                    return true;
                }
                let html = error_page(failing_uri, &error.to_string());
                let content_uri = if failing_uri.trim().is_empty() {
                    webview
                        .uri()
                        .as_deref()
                        .filter(|uri| !uri.is_empty())
                        .unwrap_or("about:blank")
                        .to_string()
                } else {
                    failing_uri.to_string()
                };
                error_page_loading.set(true);
                webview.load_alternate_html(&html, &content_uri, Some(&content_uri));
                if let Some(ui) = weak.upgrade() {
                    ui.sync();
                }
                true
            });
        }
    }

    fn select_tab(&self, webview: &webkit6::WebView) {
        self.stack.set_visible_child(webview);
        for tab in self.tabs.borrow().iter() {
            if tab.webview == *webview {
                tab.container.add_css_class("owwrs-tab-active");
            } else {
                tab.container.remove_css_class("owwrs-tab-active");
            }
        }
        self.sync();
    }

    pub(super) fn close_tab(&self, webview: &webkit6::WebView) {
        let index = self
            .tabs
            .borrow()
            .iter()
            .position(|tab| tab.webview == *webview);

        let Some(index) = index else {
            return;
        };

        let active = self
            .stack
            .visible_child()
            .as_ref()
            .is_some_and(|widget| widget == webview.upcast_ref::<gtk::Widget>());

        let tab = self.tabs.borrow_mut().remove(index);
        self.tab_box.remove(&tab.container);
        self.stack.remove(&tab.webview);

        if self.tabs.borrow().is_empty() {
            if let Some(window) = self.window.upgrade() {
                window.close();
            }
            return;
        }

        if active {
            let next = index.min(self.tabs.borrow().len() - 1);
            let target = self.tabs.borrow()[next].webview.clone();
            self.select_tab(&target);
        } else {
            self.sync();
        }
    }

    pub(super) fn close_current_tab(&self) {
        if let Some(webview) = self.current_webview() {
            self.close_tab(&webview);
        }
    }
}
