use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use tracing::info;
use webkit6::prelude::*;

use super::card;
use super::redirects::{is_redirect_status, same_site, same_url};

/// Redirección HTTP automática pendiente de avisar al llegar al destino.
struct PendingRedirect {
    origin: String,
    target: String,
}

/// Avisa de redirecciones hacia otro sitio sin frenar las navegaciones que el
/// usuario ha iniciado.
///
/// Las respuestas HTTP 3xx se dejan seguir y, si la navegación no la inició el
/// usuario, se muestra la tarjeta sobre la página de destino. Las redirecciones
/// por JavaScript o `<meta http-equiv="refresh">` se detectan al terminar de
/// cargar. Cada pestaña tiene su propio `Guard`; solo se comparte el estado de
/// activación.
pub struct Guard {
    enabled: Rc<Cell<bool>>,
    webview: glib::WeakRef<webkit6::WebView>,
    /// La navegación principal actual la inició el usuario (clic, formulario,
    /// atrás/adelante o recarga).
    user_initiated: Cell<bool>,
    pending: RefCell<Option<PendingRedirect>>,
}

impl Guard {
    pub fn new(enabled: Rc<Cell<bool>>) -> Self {
        Self {
            enabled,
            webview: glib::WeakRef::new(),
            user_initiated: Cell::new(false),
            pending: RefCell::new(None),
        }
    }

    /// Olvida el estado de la pestaña al cambiar la opción de redirecciones.
    pub fn reset(&self) {
        self.user_initiated.set(false);
        self.pending.borrow_mut().take();
    }

    pub fn attach(self: &Rc<Self>, webview: &webkit6::WebView) {
        self.webview.set(Some(webview));
        self.watch_policy(webview);
    }

    fn watch_policy(self: &Rc<Self>, webview: &webkit6::WebView) {
        let guard = Rc::clone(self);
        webview.connect_decide_policy(move |webview, decision, _| {
            if let Some(navigation) = decision.downcast_ref::<webkit6::NavigationPolicyDecision>() {
                guard.track_navigation(navigation);
                return false;
            }
            let Some(response) = decision.downcast_ref::<webkit6::ResponsePolicyDecision>() else {
                return false;
            };
            guard.check_http_redirect(webview, response)
        });
    }

    fn track_navigation(&self, decision: &webkit6::NavigationPolicyDecision) {
        let Some(action) = decision.navigation_action() else {
            return;
        };
        // WebKit repite la acción por cada salto de una redirección: el gesto
        // original del usuario debe conservarse hasta llegar al destino.
        if action.is_redirect() {
            return;
        }

        let user_initiated = action.is_user_gesture()
            || matches!(
                action.navigation_type(),
                webkit6::NavigationType::BackForward
                    | webkit6::NavigationType::Reload
                    | webkit6::NavigationType::FormResubmitted
            );
        self.user_initiated.set(user_initiated);
        self.pending.borrow_mut().take();
    }

    fn check_http_redirect(
        &self,
        webview: &webkit6::WebView,
        response: &webkit6::ResponsePolicyDecision,
    ) -> bool {
        if !self.enabled.get() || !response.is_main_frame_main_resource() {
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
        let origin = webview.uri().map(|uri| uri.to_string()).unwrap_or_default();

        // Mismo sitio, redirección iniciada por el usuario o aviso desactivado:
        // dejar que WebKit siga la navegación con normalidad.
        if !should_warn(&origin, &target, self.user_initiated.get()) {
            return false;
        }

        info!("redirección automática hacia {target}");
        *self.pending.borrow_mut() = Some(PendingRedirect { origin, target });
        false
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

        if let Some(pending) = self.pending.borrow_mut().take()
            && same_url(&pending.target, &uri)
        {
            self.show_card(&pending.origin, &pending.target);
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
        self.show_card(payload, payload);
    }

    fn show_card(&self, origin: &str, target: &str) {
        if let Some(webview) = self.webview.upgrade() {
            webview.evaluate_javascript(
                &card::show_script(origin),
                None,
                None,
                None::<&gtk4::gio::Cancellable>,
                |_| {},
            );
            info!("redirección a otro sitio avisada hacia {target}");
        }
    }
}

fn should_warn(origin: &str, target: &str, user_initiated: bool) -> bool {
    origin.starts_with("http") && !same_site(origin, target) && !user_initiated
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_user_initiated_redirects_without_warning() {
        assert!(!should_warn(
            "https://duckduckgo.com/?q=test",
            "https://example.com/result",
            true
        ));
    }

    #[test]
    fn warns_about_automatic_cross_site_redirects() {
        assert!(should_warn(
            "https://example.com",
            "https://other.net",
            false
        ));
    }

    #[test]
    fn ignores_same_site_and_non_http_redirects() {
        assert!(!should_warn(
            "https://duckduckgo.com/?q=test",
            "https://html.duckduckgo.com/html/?q=test",
            false
        ));
        assert!(!should_warn("owwrs://nueva", "https://example.com", false));
    }
}
