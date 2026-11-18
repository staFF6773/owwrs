use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use tracing::info;
use webkit6::prelude::*;

use super::card;
use super::redirects::{is_redirect_status, same_site};

/// Pide permiso antes de seguir redirecciones hacia otro sitio.
///
/// WebKitGTK no permite observar ni frenar las navegaciones que el propio
/// documento inicia (`location.href`, `location.assign`, `replace`), y
/// redefinir `location` no es posible. Por eso:
///
/// - Las respuestas HTTP 3xx se detienen en `decide-policy` y se repite la
///   petición sin la cabecera que no debe seguir.
/// - El resto se avisa con una tarjeta dentro de la página, generada al
///   commitear el documento.
///
/// Las páginas del mismo sitio no preguntan.
#[derive(Default)]
pub struct Guard {
    enabled: Cell<bool>,
    webview: glib::WeakRef<webkit6::WebView>,
    /// Destinos ya aceptados por el usuario.
    approved: RefCell<HashSet<String>>,
}

impl Guard {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled: Cell::new(enabled),
            ..Self::default()
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.set(enabled);
        self.approved.borrow_mut().clear();
    }

    pub fn attach(self: &Rc<Self>, webview: &webkit6::WebView) {
        self.webview.set(Some(webview));
        self.watch_http(webview);
    }

    fn watch_http(self: &Rc<Self>, webview: &webkit6::WebView) {
        let guard = Rc::clone(self);
        webview.connect_decide_policy(move |webview, decision, _| {
            let Some(response) = decision.downcast_ref::<webkit6::ResponsePolicyDecision>() else {
                return false;
            };
            if !guard.enabled.get() || !response.is_main_frame_main_resource() {
                return false;
            }
            let Some(status) = response.response().map(|info| info.status_code()) else {
                return false;
            };
            if !is_redirect_status(status) {
                return false;
            }

            let target = response
                .request()
                .and_then(|request| request.uri())
                .map(|uri| uri.to_string())
                .unwrap_or_default();
            let origin = webview
                .uri()
                .map(|uri| uri.to_string())
                .unwrap_or_default();

            if !origin.starts_with("http") || same_site(&origin, &target) {
                return false;
            }
            if guard.approved.borrow_mut().remove(&target) {
                return false;
            }

            // Pedimos la misma dirección como navegación normal: WebKit la
            // vuelve a evaluar sin el estado intermedio del componente y el
            // destino queda registrado en el historial.
            info!("redirección HTTP detenida hacia {target}");
            decision.ignore();
            webview.load_uri(&target);
            false
        });
    }

    /// Pinta la tarjeta de aviso en la página recién cargada.
    pub fn document_loaded(self: &Rc<Self>, webview: &webkit6::WebView) {
        if !self.enabled.get() {
            return;
        }
        let Some(uri) = webview.uri().map(|uri| uri.to_string()) else {
            return;
        };
        if !uri.starts_with("http") {
            return;
        }
        let weak = Rc::downgrade(self);
        webview.evaluate_javascript(
            card::INIT_SCRIPT,
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            move |result| {
                let Ok(value) = result else {
                    return;
                };
                let text = value.to_str();
                if text.is_empty() {
                    return;
                }
                if let Some(guard) = weak.upgrade() {
                    guard.report(&uri, &text);
                }
            },
        );
    }

    fn report(&self, origin: &str, payload: &str) {
        if !self.enabled.get() || same_site(origin, payload) {
            return;
        }
        if let Some(webview) = self.webview.upgrade() {
            webview.evaluate_javascript(
                &card::show_script(payload),
                None,
                None,
                None::<&gtk4::gio::Cancellable>,
                |_| {},
            );
            info!("redirección a otro sitio avisada hacia {payload}");
        }
    }
}
