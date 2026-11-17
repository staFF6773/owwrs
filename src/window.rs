use std::cell::RefCell;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use tracing::warn;
use webkit6::prelude::*;

use crate::config::Config;
use crate::engine::Engine;
use crate::history::{HistoryEntry, HistoryStore};
use crate::url;

struct Ui {
    window: gtk::glib::WeakRef<adw::ApplicationWindow>,
    view: adw::TabView,
    entry: gtk::Entry,
    back: gtk::Button,
    forward: gtk::Button,
    reload: gtk::Button,
    progress: gtk::ProgressBar,
    new_tab_button: gtk::Button,
    menu_new_tab: gtk::Button,
    popover: gtk::Popover,
    history_list: gtk::ListBox,
    quit_button: gtk::Button,
    engine: Rc<Engine>,
    history: Rc<RefCell<HistoryStore>>,
    config: Rc<Config>,
}

pub fn build(
    app: &adw::Application,
    engine: Rc<Engine>,
    history: Rc<RefCell<HistoryStore>>,
    config: Rc<Config>,
) -> adw::ApplicationWindow {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Owwrs")
        .icon_name("owwrs")
        .default_width(1100)
        .default_height(760)
        .build();

    let tab_view = adw::TabView::new();
    let tab_bar = adw::TabBar::new();
    tab_bar.set_view(Some(&tab_view));
    tab_bar.set_autohide(false);
    tab_bar.set_expand_tabs(true);

    let header = adw::HeaderBar::new();

    let back = icon_button("go-previous-symbolic", "Atrás");
    let forward = icon_button("go-next-symbolic", "Adelante");
    let reload = icon_button("view-refresh-symbolic", "Recargar");
    header.pack_start(&back);
    header.pack_start(&forward);
    header.pack_start(&reload);

    let entry = gtk::Entry::builder()
        .placeholder_text("Buscar o introducir una dirección")
        .hexpand(true)
        .build();
    entry.set_width_chars(50);
    header.set_title_widget(Some(&entry));

    let new_tab_button = icon_button("tab-new-symbolic", "Nueva pestaña");
    header.pack_end(&new_tab_button);

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("Menú")
        .build();
    header.pack_end(&menu_button);

    let popover = gtk::Popover::new();
    let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    menu_box.set_margin_top(8);
    menu_box.set_margin_bottom(8);
    menu_box.set_margin_start(8);
    menu_box.set_margin_end(8);
    menu_box.set_width_request(320);

    let menu_new_tab = menu_button_item("Nueva pestaña");
    let history_label = gtk::Label::new(Some("Historial reciente"));
    history_label.set_xalign(0.0);
    history_label.add_css_class("dim-label");
    history_label.set_margin_top(8);

    let history_list = gtk::ListBox::new();
    history_list.set_selection_mode(gtk::SelectionMode::None);
    history_list.add_css_class("boxed-list");

    let separator = gtk::Separator::new(gtk::Orientation::Horizontal);
    separator.set_margin_top(6);
    separator.set_margin_bottom(6);

    let quit_button = menu_button_item("Salir");

    menu_box.append(&menu_new_tab);
    menu_box.append(&history_label);
    menu_box.append(&history_list);
    menu_box.append(&separator);
    menu_box.append(&quit_button);
    popover.set_child(Some(&menu_box));
    menu_button.set_popover(Some(&popover));

    let progress = gtk::ProgressBar::new();
    progress.set_show_text(false);
    progress.set_height_request(3);
    progress.set_visible(false);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&tab_bar);
    toolbar.add_top_bar(&progress);
    toolbar.set_content(Some(&tab_view));
    window.set_content(Some(&toolbar));

    let ui = Rc::new(Ui {
        window: window.downgrade(),
        view: tab_view,
        entry,
        back,
        forward,
        reload,
        progress,
        new_tab_button,
        menu_new_tab,
        popover,
        history_list,
        quit_button,
        engine,
        history,
        config,
    });

    wire(&ui);
    Ui::add_tab(&ui, None);

    unsafe {
        window.set_data("owwrs-ui", Rc::clone(&ui));
    }

    window
}

fn wire(ui: &Rc<Ui>) {
    connect_click(ui, &ui.back, |ui| ui.go_back());
    connect_click(ui, &ui.forward, |ui| ui.go_forward());
    connect_click(ui, &ui.reload, |ui| ui.reload_or_stop());
    connect_click(ui, &ui.new_tab_button, |ui| Ui::add_tab(ui, None));
    connect_click(ui, &ui.menu_new_tab, |ui| {
        ui.popover.popdown();
        Ui::add_tab(ui, None);
    });
    connect_click(ui, &ui.quit_button, |ui| {
        if let Some(window) = ui.window.upgrade() {
            window.close();
        }
    });

    {
        let weak = Rc::downgrade(ui);
        ui.view.connect_selected_page_notify(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.sync();
            }
        });
    }

    {
        let weak = Rc::downgrade(ui);
        ui.view.connect_page_detached(move |view, _, _| {
            if view.n_pages() == 0
                && let Some(ui) = weak.upgrade()
                && let Some(window) = ui.window.upgrade()
            {
                window.close();
            }
        });
    }

    {
        let weak = Rc::downgrade(ui);
        ui.entry.connect_activate(move |entry| {
            if let Some(ui) = weak.upgrade() {
                ui.navigate(&entry.text());
                if let Some(webview) = ui.current_webview() {
                    webview.grab_focus();
                }
            }
        });
    }

    {
        let weak = Rc::downgrade(ui);
        ui.popover.connect_show(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.refresh_history_menu();
            }
        });
    }

    wire_keyboard(ui);
}

fn connect_click<F>(ui: &Rc<Ui>, button: &gtk::Button, action: F)
where
    F: Fn(&Rc<Ui>) + 'static,
{
    let weak = Rc::downgrade(ui);
    button.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            action(&ui);
        }
    });
}

fn wire_keyboard(ui: &Rc<Ui>) {
    let controller = gtk::EventControllerKey::new();
    let weak = Rc::downgrade(ui);

    controller.connect_key_pressed(move |_, key, _, state| {
        let Some(ui) = weak.upgrade() else {
            return gtk::glib::Propagation::Proceed;
        };

        let control = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
        let alt = state.contains(gtk::gdk::ModifierType::ALT_MASK);

        let handled = if control && key == gtk::gdk::Key::t {
            Ui::add_tab(&ui, None);
            true
        } else if control && key == gtk::gdk::Key::w {
            ui.close_current_tab();
            true
        } else if control && key == gtk::gdk::Key::l {
            ui.entry.grab_focus();
            ui.entry.select_region(0, -1);
            true
        } else if (control && key == gtk::gdk::Key::r) || key == gtk::gdk::Key::F5 {
            ui.reload_or_stop();
            true
        } else if alt && key == gtk::gdk::Key::Left {
            ui.go_back();
            true
        } else if alt && key == gtk::gdk::Key::Right {
            ui.go_forward();
            true
        } else if key == gtk::gdk::Key::Escape {
            ui.stop();
            true
        } else {
            false
        };

        if handled {
            gtk::glib::Propagation::Stop
        } else {
            gtk::glib::Propagation::Proceed
        }
    });

    if let Some(window) = ui.window.upgrade() {
        window.add_controller(controller);
    }
}

impl Ui {
    fn add_tab(self: &Rc<Self>, initial: Option<&str>) {
        let webview = self.engine.create_webview();
        let page = self.view.append(&webview);
        page.set_title("Nueva pestaña");
        page.set_loading(true);

        {
            let page = page.clone();
            let weak = Rc::downgrade(self);
            webview.connect_title_notify(move |webview| {
                let title = webview
                    .title()
                    .map(|title| title.to_string())
                    .unwrap_or_default();
                page.set_title(if title.is_empty() {
                    "Nueva pestaña"
                } else {
                    &title
                });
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
            let page = page.clone();
            let weak = Rc::downgrade(self);
            webview.connect_load_changed(move |webview, event| match event {
                webkit6::LoadEvent::Started => {
                    page.set_loading(true);
                    if let Some(ui) = weak.upgrade() {
                        ui.sync();
                    }
                }
                webkit6::LoadEvent::Committed => {
                    if let Some(ui) = weak.upgrade() {
                        ui.sync();
                    }
                }
                webkit6::LoadEvent::Finished => {
                    page.set_loading(false);
                    if let Some(ui) = weak.upgrade() {
                        ui.record_history(webview);
                        ui.sync();
                    }
                }
                _ => {}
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
            webview.connect_load_failed(move |webview, _, failing_uri, error| {
                let html = error_page(failing_uri, &error.to_string());
                webview.load_html(&html, None);
                if let Some(ui) = weak.upgrade() {
                    ui.sync();
                }
                true
            });
        }

        self.view.set_selected_page(&page);

        let target = initial.unwrap_or(&self.config.homepage);
        if target.is_empty() || target == "about:blank" {
            self.entry.grab_focus();
        }
        webview.load_uri(if target.is_empty() {
            "about:blank"
        } else {
            target
        });
        self.sync();
    }

    fn current_webview(&self) -> Option<webkit6::WebView> {
        self.view
            .selected_page()
            .map(|page| page.child())
            .and_then(|widget| widget.downcast::<webkit6::WebView>().ok())
    }

    fn navigate(&self, input: &str) {
        if let Some(webview) = self.current_webview() {
            let uri = url::normalize(input, &self.config.search_engine);
            webview.load_uri(&uri);
        }
    }

    fn close_current_tab(&self) {
        if let Some(page) = self.view.selected_page() {
            self.view.close_page(&page);
        }
    }

    fn go_back(&self) {
        if let Some(webview) = self.current_webview() {
            webview.go_back();
        }
    }

    fn go_forward(&self) {
        if let Some(webview) = self.current_webview() {
            webview.go_forward();
        }
    }

    fn stop(&self) {
        if let Some(webview) = self.current_webview() {
            webview.stop_loading();
        }
    }

    fn reload_or_stop(&self) {
        if let Some(webview) = self.current_webview() {
            if webview.is_loading() {
                webview.stop_loading();
            } else {
                webview.reload();
            }
        }
    }

    fn record_history(&self, webview: &webkit6::WebView) {
        let (Some(uri), Some(title)) = (webview.uri(), webview.title()) else {
            return;
        };

        if let Err(error) = self.history.borrow().record(uri.as_str(), title.as_str()) {
            warn!("no se pudo guardar el historial: {error}");
        }
    }

    fn refresh_history_menu(self: &Rc<Self>) {
        while let Some(child) = self.history_list.first_child() {
            self.history_list.remove(&child);
        }

        let entries = self.history.borrow().recent(8).unwrap_or_default();

        if entries.is_empty() {
            let label = gtk::Label::new(Some("Sin historial todavía"));
            label.add_css_class("dim-label");
            label.set_margin_top(6);
            label.set_margin_bottom(6);
            self.history_list.append(&label);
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

    fn sync(&self) {
        let Some(webview) = self.current_webview() else {
            self.entry.set_text("");
            self.back.set_sensitive(false);
            self.forward.set_sensitive(false);
            self.progress.set_visible(false);
            if let Some(window) = self.window.upgrade() {
                window.set_title(Some("Owwrs"));
            }
            return;
        };

        if !self.entry.has_focus() {
            self.entry
                .set_text(webview.uri().as_deref().unwrap_or_default());
        }

        self.back.set_sensitive(webview.can_go_back());
        self.forward.set_sensitive(webview.can_go_forward());

        if webview.is_loading() {
            self.reload.set_icon_name("process-stop-symbolic");
            self.reload.set_tooltip_text(Some("Detener"));
        } else {
            self.reload.set_icon_name("view-refresh-symbolic");
            self.reload.set_tooltip_text(Some("Recargar"));
        }

        let progress = webview.estimated_load_progress();
        self.progress.set_fraction(progress);
        self.progress.set_visible(webview.is_loading());

        if let Some(page) = self.view.selected_page() {
            let title = page.title();
            let title = if title.is_empty() {
                "Owwrs".to_string()
            } else {
                format!("{title} — Owwrs")
            };
            if let Some(window) = self.window.upgrade() {
                window.set_title(Some(&title));
            }
        }
    }
}

fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(tooltip));
    button.set_focus_on_click(false);
    button.add_css_class("flat");
    button
}

fn menu_button_item(label: &str) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.set_halign(gtk::Align::Fill);
    button.add_css_class("flat");
    button
}

fn history_button(entry: &HistoryEntry) -> gtk::Button {
    let title = if entry.title.is_empty() {
        &entry.url
    } else {
        &entry.title
    };

    let title_label = gtk::Label::new(Some(title));
    title_label.set_xalign(0.0);
    title_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_label.set_max_width_chars(40);

    let url_label = gtk::Label::new(Some(&entry.url));
    url_label.set_xalign(0.0);
    url_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    url_label.set_max_width_chars(40);
    url_label.add_css_class("dim-label");

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_margin_top(6);
    content.set_margin_bottom(6);
    content.set_margin_start(6);
    content.set_margin_end(6);
    content.append(&title_label);
    content.append(&url_label);

    let button = gtk::Button::new();
    button.set_child(Some(&content));
    button.set_halign(gtk::Align::Fill);
    button.add_css_class("flat");
    button
}

fn error_page(uri: &str, message: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Error de carga</title>
<style>
  body {{
    background: #1d1d20;
    color: #f2f2f2;
    font-family: system-ui, sans-serif;
    margin: 0;
    display: grid;
    place-items: center;
    min-height: 100vh;
  }}
  main {{ max-width: 44rem; padding: 2rem; }}
  h1 {{ font-weight: 600; }}
  code {{ color: #8ab4f8; word-break: break-all; }}
  .hint {{ color: #b8b8b8; }}
</style>
</head>
<body>
<main>
  <h1>No se pudo cargar la página</h1>
  <p class="hint">{message}</p>
  <p><code>{uri}</code></p>
  <p class="hint">Comprueba la dirección y tu conexión, o pulsa Atrás para volver.</p>
</main>
</body>
</html>"#,
        message = html_escape(message),
        uri = html_escape(uri),
    )
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
