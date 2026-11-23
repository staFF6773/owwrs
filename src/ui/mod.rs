mod context_menu;
mod error_page;
mod menu;
pub mod new_tab;
mod tabs;
mod widgets;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4::{gio, glib};
use tracing::warn;
use webkit6::prelude::*;

use crate::config::{Config, CookieMode, HistoryMode};
use crate::engine::{self, Engine, Guard};
use crate::history::HistoryStore;
use crate::url;

use widgets::{icon_button, menu_button_item, menu_check_item, title_icon};

/// Número de mosaicos de la página de nueva pestaña.
const NEW_TAB_TILES: usize = 8;

struct Tab {
    webview: webkit6::WebView,
    container: gtk::Box,
    redirects: Rc<Guard>,
}

pub(crate) struct Ui {
    window: glib::WeakRef<gtk::ApplicationWindow>,
    stack: gtk::Stack,
    tab_strip: gtk::Box,
    toolbar: gtk::Box,
    tab_box: gtk::Box,
    tabs: RefCell<Vec<Tab>>,
    /// Texto escrito en el buscador de la pestaña visible; la barra de
    /// direcciones lo muestra mientras la página es la de nueva pestaña.
    new_tab_input: RefCell<String>,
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
    history_persistent: gtk::CheckButton,
    history_session: gtk::CheckButton,
    history_disabled: gtk::CheckButton,
    clear_history_button: gtk::Button,
    quit_button: gtk::Button,
    block_redirects: gtk::CheckButton,
    video_fullscreen: gtk::CheckButton,
    cookie_persistent: gtk::CheckButton,
    cookie_session: gtk::CheckButton,
    cookie_disabled: gtk::CheckButton,
    cookie_status: gtk::Label,
    clear_cookies_button: gtk::Button,
    redirects_enabled: Rc<Cell<bool>>,
    engine: Rc<Engine>,
    history: Rc<RefCell<HistoryStore>>,
    config: Rc<RefCell<Config>>,
}

pub fn build(
    app: &gtk::Application,
    engine: Rc<Engine>,
    history: Rc<RefCell<HistoryStore>>,
    config: Rc<RefCell<Config>>,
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

    let mode_label = gtk::Label::new(Some("Modo de historial"));
    mode_label.add_css_class("owwrs-menu-section");
    mode_label.set_xalign(0.0);

    let history_persistent = menu_check_item("Guardar historial");
    let history_session = menu_check_item("Solo esta sesión");
    let history_disabled = menu_check_item("No guardar historial");
    history_session.set_group(Some(&history_persistent));
    history_disabled.set_group(Some(&history_persistent));

    match config.borrow().history_mode {
        HistoryMode::Persistent => history_persistent.set_active(true),
        HistoryMode::Session => history_session.set_active(true),
        HistoryMode::Disabled => history_disabled.set_active(true),
    }

    let clear_history_button = menu_button_item("Borrar historial…");
    clear_history_button.add_css_class("owwrs-menu-danger");

    let bottom_separator = gtk::Separator::new(gtk::Orientation::Horizontal);
    bottom_separator.set_margin_top(6);
    bottom_separator.set_margin_bottom(6);

    let privacy_label = gtk::Label::new(Some("Privacidad"));
    privacy_label.add_css_class("owwrs-menu-section");
    privacy_label.set_xalign(0.0);

    let block_redirects = menu_check_item("Avisar de redirecciones a otros sitios");
    block_redirects.set_active(config.borrow().block_redirects);

    let video_fullscreen = menu_check_item("Permitir pantalla completa en vídeo");
    video_fullscreen.set_active(config.borrow().video_fullscreen);

    let cookie_label = gtk::Label::new(Some("Cookies"));
    cookie_label.add_css_class("owwrs-menu-section");
    cookie_label.set_xalign(0.0);

    let cookie_persistent = menu_check_item("Guardar cookies cifradas");
    let cookie_session = menu_check_item("Solo esta sesión");
    let cookie_disabled = menu_check_item("Bloquear cookies");
    cookie_session.set_group(Some(&cookie_persistent));
    cookie_disabled.set_group(Some(&cookie_persistent));

    match config.borrow().cookie_mode {
        CookieMode::Persistent => cookie_persistent.set_active(true),
        CookieMode::Session => cookie_session.set_active(true),
        CookieMode::Disabled => cookie_disabled.set_active(true),
    }

        if config.borrow().private_mode {
            cookie_persistent.set_sensitive(false);
            cookie_session.set_sensitive(false);
            cookie_disabled.set_sensitive(false);
            cookie_session.set_active(true);
        }

        let cookie_status = gtk::Label::new(None);
    cookie_status.add_css_class("owwrs-muted");
    cookie_status.set_xalign(0.0);
    cookie_status.set_wrap(true);
    cookie_status.set_margin_top(4);
    cookie_status.set_margin_bottom(4);

    let clear_cookies_button = menu_button_item("Borrar cookies…");
    clear_cookies_button.add_css_class("owwrs-menu-danger");

    let quit_button = menu_button_item("Salir");

    menu_box.append(&menu_new_tab);
    menu_box.append(&privacy_label);
    menu_box.append(&block_redirects);
    menu_box.append(&video_fullscreen);
    menu_box.append(&history_label);
    menu_box.append(&history_scroll);
    menu_box.append(&separator);
    menu_box.append(&mode_label);
    menu_box.append(&history_persistent);
    menu_box.append(&history_session);
    menu_box.append(&history_disabled);
    menu_box.append(&clear_history_button);
    menu_box.append(&bottom_separator);
    menu_box.append(&cookie_label);
    menu_box.append(&cookie_persistent);
    menu_box.append(&cookie_session);
    menu_box.append(&cookie_disabled);
    menu_box.append(&cookie_status);
    menu_box.append(&clear_cookies_button);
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
        tab_strip: tab_strip.clone(),
        toolbar: toolbar.clone(),
        tab_box,
        tabs: RefCell::new(Vec::new()),
        new_tab_input: RefCell::new(String::new()),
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
        history_persistent,
        history_session,
        history_disabled,
        clear_history_button,
        quit_button,
        redirects_enabled: Rc::new(Cell::new(block_redirects.is_active())),
        block_redirects,
        video_fullscreen,
        cookie_persistent,
        cookie_session,
        cookie_disabled,
        cookie_status,
        clear_cookies_button,
        engine,
        history,
        config,
    });

    wire(&ui);
    ui.update_cookie_status();
    register_internal_scheme(&ui);
    Ui::add_tab(&ui, None);

    unsafe {
        window.set_data("owwrs-ui", Rc::clone(&ui));
    }

    window
}

/// Sirve `owwrs://nueva` como una navegación normal. Si se usara `load_html`,
/// WebKit la ocultaría del historial y Atrás acabaría en `about:blank`.
fn register_internal_scheme(ui: &Rc<Ui>) {
    let Some(context) = webkit6::WebContext::default() else {
        warn!("no se pudo obtener el contexto de WebKit");
        return;
    };
    let weak = Rc::downgrade(ui);
    context.register_uri_scheme("owwrs", move |request| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let bytes = glib::Bytes::from_owned(ui.new_tab_html().into_bytes());
        let stream = gio::MemoryInputStream::from_bytes(&bytes);
        request.finish(
            &stream,
            bytes.len() as i64,
            Some("text/html; charset=utf-8"),
        );
    });
}

fn wire(ui: &Rc<Ui>) {
    connect_click(ui, &ui.back, |ui| ui.go_back());
    connect_click(ui, &ui.forward, |ui| ui.go_forward());
    connect_click(ui, &ui.reload, |ui| ui.reload_or_stop());
    connect_click(ui, &ui.home, |ui| {
        let target = ui.config.borrow().homepage.clone();
        let on_new_tab = ui
            .current_webview()
            .and_then(|webview| webview.uri())
            .as_deref()
            .is_some_and(new_tab::is_uri);
        if on_new_tab {
            return;
        }
        ui.navigate(if target.trim().is_empty() || target == "about:blank" {
            new_tab::URI
        } else {
            &target
        });
    });
    connect_click(ui, &ui.new_tab_button, |ui| Ui::add_tab(ui, None));
    connect_click(ui, &ui.menu_new_tab, |ui| {
        ui.popover.popdown();
        Ui::add_tab(ui, None);
    });
    {
        let weak = Rc::downgrade(ui);
        ui.video_fullscreen.connect_toggled(move |check| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let enabled = check.is_active();
            {
                let mut config = ui.config.borrow_mut();
                config.video_fullscreen = enabled;
                if let Err(error) = config.save() {
                    warn!("no se pudo guardar la configuración: {error}");
                }
            }
            ui.engine.set_video_fullscreen(enabled);
        });
    }
    connect_history_mode(ui, &ui.history_persistent, HistoryMode::Persistent);
    connect_history_mode(ui, &ui.history_session, HistoryMode::Session);
    connect_history_mode(ui, &ui.history_disabled, HistoryMode::Disabled);
    connect_click(ui, &ui.clear_history_button, |ui| {
        ui.confirm_clear_history();
    });
    connect_cookie_mode(ui, &ui.cookie_persistent, CookieMode::Persistent);
    connect_cookie_mode(ui, &ui.cookie_session, CookieMode::Session);
    connect_cookie_mode(ui, &ui.cookie_disabled, CookieMode::Disabled);
    connect_click(ui, &ui.clear_cookies_button, |ui| {
        ui.confirm_clear_cookies();
    });
    {
        let weak = Rc::downgrade(ui);
        ui.block_redirects.connect_toggled(move |check| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let enabled = check.is_active();
            {
                let mut config = ui.config.borrow_mut();
                config.block_redirects = enabled;
                if let Err(error) = config.save() {
                    warn!("no se pudo guardar la configuración: {error}");
                }
            }
            ui.redirects_enabled.set(enabled);
            for tab in ui.tabs.borrow().iter() {
                tab.redirects.reset();
            }
        });
    }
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

fn connect_history_mode(ui: &Rc<Ui>, button: &gtk::CheckButton, mode: HistoryMode) {
    let weak = Rc::downgrade(ui);
    button.connect_toggled(move |button| {
        if button.is_active()
            && let Some(ui) = weak.upgrade()
        {
            ui.set_history_mode(mode);
        }
    });
}

fn connect_cookie_mode(ui: &Rc<Ui>, button: &gtk::CheckButton, mode: CookieMode) {
    let weak = Rc::downgrade(ui);
    button.connect_toggled(move |button| {
        if button.is_active()
            && let Some(ui) = weak.upgrade()
        {
            ui.set_cookie_mode(mode);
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
        } else if key == gtk::gdk::Key::Escape && !ui.tab_strip.is_visible() {
            ui.leave_fullscreen();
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

fn back_item_is_blank(webview: &webkit6::WebView) -> bool {
    webview
        .back_forward_list()
        .and_then(|list| list.back_item())
        .and_then(|item| item.uri())
        .is_some_and(|uri| uri == "about:blank")
}

impl Ui {
    /// Genera el HTML de la página local con los sitios más visitados del
    /// historial. El esquema `owwrs://` lo sirve como una navegación normal.
    fn new_tab_html(&self) -> String {
        let entries = self.history.borrow().top_sites(NEW_TAB_TILES);
        if let Err(error) = &entries {
            warn!("no se pudieron leer los sitios más visitados: {error}");
        }
        let tiles: Vec<new_tab::Tile> = entries
            .unwrap_or_default()
            .into_iter()
            .map(|entry| new_tab::Tile {
                title: entry.title,
                uri: entry.url,
            })
            .collect();
        new_tab::page(&tiles)
    }

    fn open_new_tab(&self, webview: &webkit6::WebView) {
        webview.load_uri(new_tab::URI);
    }

    /// El buscador de la página de nueva pestaña escribe en la barra de
    /// direcciones.
    pub(crate) fn show_edited_address(&self, text: &str) {
        *self.new_tab_input.borrow_mut() = text.to_string();
        if !self.entry.has_focus() {
            self.entry.set_text(text);
        }
    }

    fn current_webview(&self) -> Option<webkit6::WebView> {
        self.stack
            .visible_child()
            .and_then(|widget| widget.downcast::<webkit6::WebView>().ok())
    }

    pub(crate) fn navigate(&self, input: &str) {
        if let Some(webview) = self.current_webview() {
            let target = if input.trim().is_empty() {
                new_tab::URI.to_string()
            } else {
                let search_engine = self.config.borrow().search_engine.clone();
                url::normalize(input, &search_engine)
            };
            self.new_tab_input.borrow_mut().clear();
            webview.load_uri(&target);
        }
    }

    fn go_back(&self) {
        if let Some(webview) = self.current_webview() {
            if back_item_is_blank(&webview) {
                if !webview.uri().as_deref().is_some_and(new_tab::is_uri) {
                    self.open_new_tab(&webview);
                }
                return;
            }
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
        if engine::is_internal(&uri) {
            return;
        }

        if let Err(error) = self.history.borrow().record(uri.as_str(), title.as_str()) {
            warn!("no se pudo guardar el historial: {error}");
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

        let on_new_tab = webview.uri().as_deref().is_some_and(new_tab::is_uri);
        if !self.entry.has_focus() {
            if on_new_tab {
                let text = self.new_tab_input.borrow().clone();
                self.entry.set_text(&text);
            } else {
                self.entry
                    .set_text(webview.uri().as_deref().unwrap_or_default());
            }
        }

        let can_go_back = webview.can_go_back() && !(on_new_tab && back_item_is_blank(&webview));
        self.back.set_sensitive(can_go_back);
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

    /// El sitio (p. ej. un vídeo) pide pantalla completa. Se ocultan la barra
    /// de pestañas y la de herramientas; con Esc se recupera la interfaz sin
    /// salir antes de la pantalla completa.
    pub(crate) fn enter_fullscreen(self: &Rc<Self>) {
        self.tab_strip.set_visible(false);
        self.toolbar.set_visible(false);
        if let Some(window) = self.window.upgrade() {
            window.fullscreen();
        }
        if let Some(webview) = self.current_webview() {
            webview.grab_focus();
        }
    }

    pub(crate) fn leave_fullscreen(self: &Rc<Self>) {
        self.tab_strip.set_visible(true);
        self.toolbar.set_visible(true);
        if let Some(window) = self.window.upgrade() {
            window.unfullscreen();
        }
        if let Some(webview) = self.current_webview() {
            webview.grab_focus();
        }
    }
}
