//! Menú contextual de la página, con la estética de Firefox 33.
//!
//! WebKit entrega su propio menú y se descarta; se construye uno con GTK y la
//! misma hoja de estilos del navegador. Las acciones que dependen de la página
//! (atrás, recargar, copiar, pegar…) se ejecutan sobre la webview en la que se
//! abrió el menú.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use webkit6::prelude::*;

use super::Ui;
use super::widgets::menu_button_item;

/// Lo que había bajo el puntero al abrir el menú.
#[derive(Default)]
struct Target {
    link: Option<String>,
    image: Option<String>,
    media: Option<String>,
    has_selection: bool,
    editable: bool,
}

impl Target {
    fn from_hit(hit: &webkit6::HitTestResult) -> Self {
        let text = |value: Option<glib::GString>| {
            value
                .map(|value| value.to_string())
                .filter(|value| !value.is_empty())
        };
        Self {
            link: text(hit.link_uri()),
            image: text(hit.image_uri()),
            media: text(hit.media_uri()),
            has_selection: hit.context_is_selection(),
            editable: hit.context_is_editable(),
        }
    }
}

fn separator() -> gtk::Separator {
    gtk::Separator::new(gtk::Orientation::Horizontal)
}

fn point(x: f64, y: f64) -> gtk::gdk::Rectangle {
    gtk::gdk::Rectangle::new(x.round() as i32, y.round() as i32, 1, 1)
}

fn copy_to_clipboard(text: Option<&str>) {
    if let (Some(text), Some(display)) = (text, gtk::gdk::Display::default()) {
        display.clipboard().set_text(text);
    }
}

/// Coordenadas del gesto relativas al widget, listas para `set_pointing_to`.
fn view_point(_view: &webkit6::WebView, x: f64, y: f64) -> (f64, f64) {
    (x, y)
}

impl Ui {
    /// Sustituye el menú de WebKit por el de Owwrs para esta pestaña.
    pub(crate) fn attach_context_menu(
        self: &Rc<Self>,
        webview: &webkit6::WebView,
    ) {
        let popover = gtk::Popover::new();
        popover.add_css_class("owwrs-context");
        popover.set_has_arrow(false);
        popover.set_parent(webview);

        let target = Rc::new(RefCell::new(Target::default()));
        let position = Rc::new(RefCell::new(None::<(f64, f64)>));

        // `context-menu` no incluye el punto del clic, así que se guarda al
        // pulsar el botón derecho y se usa para situar el popover.
        {
            let position = Rc::clone(&position);
            let gesture = gtk::GestureClick::new();
            gesture.set_button(gtk::gdk::BUTTON_SECONDARY);
            let view = webview.clone();
            gesture.connect_pressed(move |_, _, x, y| {
                *position.borrow_mut() = Some(view_point(&view, x, y));
            });
            webview.add_controller(gesture);
        }

        {
            let weak = Rc::downgrade(self);
            let view = webview.clone();
            let popover = popover.clone();
            let target = Rc::clone(&target);
            let position = Rc::clone(&position);
            view.connect_context_menu(move |view, _menu, hit| {
                *target.borrow_mut() = Target::from_hit(hit);
                let Some(ui) = weak.upgrade() else {
                    return true;
                };
                ui.build_context_menu(view, &popover, &target);
                match position.take() {
                    Some((x, y)) => popover.set_pointing_to(Some(&point(x, y))),
                    None => popover.set_pointing_to(None),
                }
                popover.popup();
                true
            });
        }

        {
            let popover = popover.clone();
            webview.connect_destroy(move |_| popover.unparent());
        }
    }

    fn build_context_menu(
        self: &Rc<Self>,
        webview: &webkit6::WebView,
        popover: &gtk::Popover,
        target: &Rc<RefCell<Target>>,
    ) {
        let target = target.borrow();
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
        box_.add_css_class("owwrs-context-box");

        let add = |label: &str, action: Box<dyn Fn() + 'static>| {
            let button = menu_button_item(label);
            button.add_css_class("owwrs-context-item");
            let popover = popover.clone();
            button.connect_clicked(move |_| {
                popover.popdown();
                action();
            });
            box_.append(&button);
        };

        let state = webview.editor_state();
        let can_copy = state.as_ref().is_some_and(|state| state.is_copy_available());
        let can_cut = state.as_ref().is_some_and(|state| state.is_cut_available());
        let can_paste = state
            .as_ref()
            .is_some_and(|state| state.is_paste_available());

        if webview.can_go_back() {
            let webview = webview.clone();
            add("Atrás", Box::new(move || webview.go_back()));
        }
        if webview.can_go_forward() {
            let webview = webview.clone();
            add("Adelante", Box::new(move || webview.go_forward()));
        }
        {
            let webview = webview.clone();
            add("Recargar", Box::new(move || webview.reload()));
        }
        box_.append(&separator());

        if let Some(link) = target.link.clone() {
            {
                let weak = Rc::downgrade(self);
                let link = link.clone();
                add(
                    "Abrir enlace en una pestaña nueva",
                    Box::new(move || {
                        if let Some(ui) = weak.upgrade() {
                            ui.add_tab(Some(&link));
                        }
                    }),
                );
            }
            add(
                "Copiar dirección del enlace",
                Box::new({
                    let link = link.clone();
                    move || copy_to_clipboard(Some(&link))
                }),
            );
            if let Some(image) = target.image.clone() {
                add(
                    "Copiar dirección de la imagen",
                    Box::new(move || copy_to_clipboard(Some(&image))),
                );
            }
            box_.append(&separator());
        } else if let Some(image) = target.image.clone() {
            add(
                "Copiar dirección de la imagen",
                Box::new(move || copy_to_clipboard(Some(&image))),
            );
            box_.append(&separator());
        } else if let Some(media) = target.media.clone() {
            add(
                "Copiar dirección del medio",
                Box::new(move || copy_to_clipboard(Some(&media))),
            );
            box_.append(&separator());
        }

        if target.editable || target.has_selection {
            if can_copy {
                let webview = webview.clone();
                add("Copiar", Box::new(move || webview.execute_editing_command("Copy")));
            }
            if can_cut {
                let webview = webview.clone();
                add("Cortar", Box::new(move || webview.execute_editing_command("Cut")));
            }
            if target.editable && can_paste {
                let webview = webview.clone();
                add("Pegar", Box::new(move || webview.execute_editing_command("Paste")));
            }
            if target.editable {
                let webview = webview.clone();
                add(
                    "Seleccionar todo",
                    Box::new(move || webview.execute_editing_command("SelectAll")),
                );
            }
            box_.append(&separator());
        }

        if webview.uri().is_some() {
            let weak = Rc::downgrade(self);
            let webview = webview.clone();
            add(
                "Ver código fuente",
                Box::new(move || {
                    let Some(ui) = weak.upgrade() else {
                        return;
                    };
                    let uri = webview.uri().map(|uri| uri.to_string());
                    if let Some(uri) = uri {
                        ui.open_source_tab(&uri);
                    }
                }),
            );
        }

        popover.set_child(Some(&box_));
    }
}
