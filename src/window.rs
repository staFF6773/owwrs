use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use tracing::warn;
use webkit6::prelude::*;

use crate::config::Config;
use crate::engine::Engine;
use crate::history::{HistoryEntry, HistoryStore};
use crate::url;

struct Tab {
    webview: webkit6::WebView,
    container: gtk::Box,
}

struct Ui {
    window: glib::WeakRef<gtk::ApplicationWindow>,
    stack: gtk::Stack,
    tab_box: gtk::Box,
    tabs: RefCell<Vec<Tab>>,
    next_id: Cell<u64>,
    title_label: gtk::Label,
    entry: gtk::Entry,
    back: gtk::Button,
    forward: gtk::Button,
    reload: gtk::Button,
    home: gtk::Button,
    progress: gtk::DrawingArea,
    progress_fraction: Rc<Cell<f64>>,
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
    app: &gtk::Application,
    engine: Rc<Engine>,
    history: Rc<RefCell<HistoryStore>>,
    config: Rc<Config>,
) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Owwrs")
        .icon_name("owwrs")
        .default_width(1100)
        .default_height(760)
        .build();
    window.add_css_class("owwrs-window");

    let title_label = gtk::Label::new(Some("Owwrs"));
    title_label.add_css_class("owwrs-title");
    title_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_label.set_hexpand(true);
    title_label.set_xalign(0.0);

    let controls = gtk::WindowControls::new(gtk::PackType::End);
    controls.set_decoration_layout(Some("minimize,maximize,close"));
    controls.add_css_class("owwrs-window-controls");

    let titlebar_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    titlebar_box.add_css_class("owwrs-titlebar");
    if let Some(icon) = title_icon() {
        titlebar_box.append(&icon);
    }
    titlebar_box.append(&title_label);
    titlebar_box.append(&controls);

    let titlebar = gtk::WindowHandle::new();
    titlebar.set_child(Some(&titlebar_box));
    window.set_titlebar(Some(&titlebar));

    let tab_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tab_box.add_css_class("owwrs-tabs");

    let tab_scroll = gtk::ScrolledWindow::new();
    tab_scroll.add_css_class("owwrs-tab-scroll");
    tab_scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
    tab_scroll.set_propagate_natural_height(true);
    tab_scroll.set_hexpand(true);
    tab_scroll.set_child(Some(&tab_box));

    let new_tab_button = icon_button("list-add-symbolic", "Nueva pestaña");
    new_tab_button.remove_css_class("owwrs-nav-button");
    new_tab_button.add_css_class("owwrs-new-tab");
    tab_box.append(&new_tab_button);

    let tab_strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tab_strip.add_css_class("owwrs-tabstrip");
    tab_strip.append(&tab_scroll);

    let back = icon_button("go-previous-symbolic", "Atrás");
    let forward = icon_button("go-next-symbolic", "Adelante");
    let reload = icon_button("view-refresh-symbolic", "Recargar");
    let home = icon_button("go-home-symbolic", "Inicio");

    let entry = gtk::Entry::builder()
        .placeholder_text("Buscar o introducir una dirección")
        .hexpand(true)
        .build();
    entry.add_css_class("owwrs-urlbar");
    entry.set_width_chars(50);

    let menu_button = icon_button("open-menu-symbolic", "Menú");
    menu_button.remove_css_class("owwrs-nav-button");
    menu_button.add_css_class("owwrs-menu-button");

    let popover = gtk::Popover::new();
    popover.add_css_class("owwrs-menu");

    let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    menu_box.add_css_class("owwrs-menu-box");
    menu_box.set_margin_top(8);
    menu_box.set_margin_bottom(8);
    menu_box.set_margin_start(8);
    menu_box.set_margin_end(8);
    menu_box.set_width_request(320);

    let menu_new_tab = menu_button_item("Nueva pestaña");
    let history_label = gtk::Label::new(Some("Historial reciente"));
    history_label.add_css_class("owwrs-menu-section");
    history_label.set_xalign(0.0);

    let history_list = gtk::ListBox::new();
    history_list.add_css_class("owwrs-history-list");
    history_list.set_selection_mode(gtk::SelectionMode::None);

    let history_scroll = gtk::ScrolledWindow::new();
    history_scroll.add_css_class("owwrs-history-scroll");
    history_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    history_scroll.set_has_frame(false);
    history_scroll.set_max_content_height(260);
    history_scroll.set_propagate_natural_height(true);
    history_scroll.set_child(Some(&history_list));

    let separator = gtk::Separator::new(gtk::Orientation::Horizontal);
    separator.set_margin_top(6);
    separator.set_margin_bottom(6);

    let quit_button = menu_button_item("Salir");

    menu_box.append(&menu_new_tab);
    menu_box.append(&history_label);
    menu_box.append(&history_scroll);
    menu_box.append(&separator);
    menu_box.append(&quit_button);
    popover.set_child(Some(&menu_box));
    popover.set_parent(&menu_button);
    popover.set_has_arrow(false);

    {
        let popover = popover.clone();
        menu_button.connect_destroy(move |_| popover.unparent());
    }

    {
        let popover = popover.clone();
        menu_button.connect_clicked(move |_| {
            if popover.is_visible() {
                popover.popdown();
            } else {
                popover.popup();
            }
        });
    }

    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    toolbar.add_css_class("owwrs-toolbar");
    toolbar.append(&back);
    toolbar.append(&forward);
    toolbar.append(&reload);
    toolbar.append(&home);
    toolbar.append(&entry);
    toolbar.append(&menu_button);

    let progress = gtk::DrawingArea::new();
    progress.add_css_class("owwrs-progress");
    progress.set_content_height(3);
    progress.set_hexpand(true);
    progress.set_visible(false);

    let progress_fraction = Rc::new(Cell::new(0.0_f64));
    {
        let fraction = Rc::clone(&progress_fraction);
        progress.set_draw_func(move |_, cr, width, height| {
            let fraction = fraction.get().clamp(0.0, 1.0);
            cr.set_source_rgb(0.81, 0.81, 0.81);
            cr.rectangle(0.0, 0.0, f64::from(width), f64::from(height));
            let _ = cr.fill();
            if fraction > 0.0 {
                cr.set_source_rgb(0.29, 0.56, 0.85);
                cr.rectangle(0.0, 0.0, f64::from(width) * fraction, f64::from(height));
                let _ = cr.fill();
            }
        });
    }

    let stack = gtk::Stack::new();
    stack.add_css_class("owwrs-content");
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.set_transition_type(gtk::StackTransitionType::None);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&tab_strip);
    root.append(&toolbar);
    root.append(&progress);
    root.append(&stack);
    window.set_child(Some(&root));

    let ui = Rc::new(Ui {
        window: window.downgrade(),
        stack,
        tab_box,
        tabs: RefCell::new(Vec::new()),
        next_id: Cell::new(1),
        title_label,
        entry,
        back,
        forward,
        reload,
        home,
        progress,
        progress_fraction,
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
    connect_click(ui, &ui.home, |ui| {
        let target = ui.config.homepage.clone();
        ui.navigate(if target.is_empty() {
            "about:blank"
        } else {
            &target
        });
    });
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
        ui.stack.connect_visible_child_notify(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.sync();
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
            return glib::Propagation::Proceed;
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
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });

    if let Some(window) = ui.window.upgrade() {
        window.add_controller(controller);
    }
}

impl Ui {
    fn add_tab(self: &Rc<Self>, initial: Option<&str>) {
        let webview = self.engine.create_webview();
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
            webview.connect_load_changed(move |webview, event| {
                if let Some(ui) = weak.upgrade() {
                    if event == webkit6::LoadEvent::Finished {
                        ui.record_history(webview);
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
            webview.connect_load_failed(move |webview, _, failing_uri, error| {
                let html = error_page(failing_uri, &error.to_string());
                webview.load_html(&html, None);
                if let Some(ui) = weak.upgrade() {
                    ui.sync();
                }
                true
            });
        }

        self.select_tab(&webview);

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
        self.stack
            .visible_child()
            .and_then(|widget| widget.downcast::<webkit6::WebView>().ok())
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

    fn close_tab(&self, webview: &webkit6::WebView) {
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

    fn navigate(&self, input: &str) {
        if let Some(webview) = self.current_webview() {
            let uri = url::normalize(input, &self.config.search_engine);
            webview.load_uri(&uri);
        }
    }

    fn close_current_tab(&self) {
        if let Some(webview) = self.current_webview() {
            self.close_tab(&webview);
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
            label.add_css_class("owwrs-muted");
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
            self.set_window_title("Owwrs");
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
        self.progress_fraction.set(progress);
        self.progress.queue_draw();
        self.progress.set_visible(webview.is_loading());

        let title = webview
            .title()
            .map(|title| title.to_string())
            .unwrap_or_default();
        let title = if title.is_empty() {
            "Owwrs".to_string()
        } else {
            format!("{title} — Owwrs")
        };
        self.set_window_title(&title);
    }

    fn set_window_title(&self, title: &str) {
        self.title_label.set_text(title);
        if let Some(window) = self.window.upgrade() {
            window.set_title(Some(title));
        }
    }
}

fn title_icon() -> Option<gtk::Image> {
    let bytes =
        glib::Bytes::from_static(include_bytes!("../data/icons/hicolor/48x48/apps/owwrs.png"));
    let texture = gtk::gdk::Texture::from_bytes(&bytes).ok()?;
    let icon = gtk::Image::from_paintable(Some(&texture));
    icon.set_pixel_size(20);
    icon.set_valign(gtk::Align::Center);
    icon.add_css_class("owwrs-title-icon");
    Some(icon)
}

fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(tooltip));
    button.set_focus_on_click(false);
    button.add_css_class("owwrs-nav-button");
    button
}

fn menu_button_item(label: &str) -> gtk::Button {
    let label = gtk::Label::new(Some(label));
    label.set_xalign(0.0);

    let button = gtk::Button::new();
    button.set_child(Some(&label));
    button.set_halign(gtk::Align::Fill);
    button.add_css_class("owwrs-menu-item");
    button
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

fn error_page(uri: &str, message: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Error de carga</title>
<style>
  body {{
    background: #f0f0f0;
    color: #202020;
    font-family: "Liberation Sans", "DejaVu Sans", sans-serif;
    margin: 0;
    display: grid;
    place-items: center;
    min-height: 100vh;
  }}
  main {{ max-width: 44rem; padding: 2rem; }}
  h1 {{ font-weight: 600; }}
  code {{ color: #0b57a4; word-break: break-all; }}
  .hint {{ color: #666; }}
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
