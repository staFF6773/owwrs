use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use webkit6::prelude::*;

use super::alert_page;
use super::redirects::{is_redirect_status, same_origin};

/// Vigila las redirecciones de JavaScript antes de que se ejecuten y las
/// comunica a Owwrs en lugar de seguirlas.
const WATCHER: &str = r#"
(() => {
  if (window.top !== window || window.__owwrsWatcher) return;
  window.__owwrsWatcher = true;

  const report = (value) => {
    try {
      const base = document.baseURI || location.href;
      const target = new URL(String(value), base).href;
      window.webkit.messageHandlers.owwrsRedirects.postMessage(target);
      return true;
    } catch (_) {
      return false;
    }
  };

  const href = Object.getOwnPropertyDescriptor(Location.prototype, 'href');
  if (href && href.set && href.configurable) {
    Object.defineProperty(location, 'href', {
      configurable: true,
      enumerable: true,
      get() { return href.get.call(location); },
      set(value) { report(value); },
    });
  }

  for (const name of ['assign', 'replace']) {
    const getter = Object.getOwnPropertyDescriptor(Location.prototype, name);
    const original = location[name].bind(location);
    location[name] = (value) => { report(value); };
    window.__owwrsRestore = window.__owwrsRestore || {};
    window.__owwrsRestore[name] = getter ? () => {
      delete location[name];
    } : () => { location[name] = original; };
  }
})();
"#;

/// Restaura los métodos nativos del documento actual para que el usuario
/// pueda continuar una redirección que había frenado el vigilante.
const RESUME: &str = r#"
(() => {
  const restore = window.__owwrsRestore || {};
  for (const name of ['assign', 'replace']) {
    if (restore[name]) restore[name]();
  }
})();
"#;

/// Registra una página local para mostrarla en la pestaña.
pub type AlertSink = Rc<dyn Fn(String)>;

/// Pide permiso antes de seguir redirecciones hacia otro sitio: respuestas
/// HTTP 3xx del servidor y redirecciones escritas en JavaScript.
#[derive(Default)]
pub struct Guard {
    enabled: Cell<bool>,
    /// Destinos que el usuario ya ha autorizado.
    approved: RefCell<HashSet<String>>,
    /// Documento en el que el vigilante ha frenado la última redirección.
    blocked: glib::WeakRef<webkit6::WebView>,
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

    pub fn attach(self: &Rc<Self>, webview: &webkit6::WebView, serve_alert: AlertSink) {
        self.watch_http_redirects(webview, &serve_alert);
        self.watch_script_redirects(webview, serve_alert);
    }

    fn watch_http_redirects(self: &Rc<Self>, webview: &webkit6::WebView, serve_alert: &AlertSink) {
        let guard = Rc::clone(self);
        let serve_alert = Rc::clone(serve_alert);
        webview.connect_decide_policy(move |webview, decision, _| {
            let Some(response) = decision.downcast_ref::<webkit6::ResponsePolicyDecision>() else {
                return false;
            };
            if !guard.enabled.get()
                || !response.is_main_frame_main_resource()
                || !response
                    .response()
                    .is_some_and(|info| is_redirect_status(info.status_code()))
            {
                return false;
            }

            let target = response
                .request()
                .and_then(|request| request.uri())
                .map(|uri| uri.to_string())
                .unwrap_or_default();
            let Some(origin) = webview.uri().map(|uri| uri.to_string()) else {
                return false;
            };
            if same_origin(&origin, &target) || guard.is_approved(&target) {
                return false;
            }

            decision.ignore();
            webview.stop_loading();
            webview.load_uri(origin.as_str());
            guard.show_alert(
                &serve_alert,
                webview,
                &origin,
                &target,
                format!("location.href = {};", json_string(&target)),
            );
            true
        });
    }

    fn watch_script_redirects(self: &Rc<Self>, webview: &webkit6::WebView, serve_alert: AlertSink) {
        self.blocked.set(Some(webview));

        let Some(manager) = webview.user_content_manager() else {
            return;
        };
        manager.register_script_message_handler("owwrsRedirects", None);

        let script = webkit6::UserScript::new(
            WATCHER,
            webkit6::UserContentInjectedFrames::TopFrame,
            webkit6::UserScriptInjectionTime::Start,
            &[],
            &[],
        );
        manager.add_script(&script);

        let guard = Rc::clone(self);
        manager.connect_script_message_received(Some("owwrsRedirects"), move |_, value| {
            let target = value.to_str();
            guard.script_redirect(&target, &serve_alert);
        });
    }

    fn script_redirect(self: &Rc<Self>, target: &str, serve_alert: &AlertSink) {
        // El vigilante solo existe en la página principal, así que el mensaje
        // llega en nombre de ese documento.
        if !self.enabled.get() || target.is_empty() || self.is_approved(target) {
            return;
        }
        let Some(webview) = self.blocked.upgrade() else {
            return;
        };
        let origin = webview.uri().map(|uri| uri.to_string()).unwrap_or_default();
        if !origin.starts_with("http") || same_origin(&origin, target) {
            return;
        }

        self.show_alert(serve_alert, &webview, &origin, target, RESUME.to_string());
    }

    fn is_approved(&self, target: &str) -> bool {
        self.approved.borrow_mut().remove(target)
    }

    /// Muestra el aviso y espera la decisión del usuario.
    ///
    /// `resume` es el script que continúa la redirección cuando el usuario la
    /// acepta: restaurar los métodos del documento o navegar directamente.
    fn show_alert(
        self: &Rc<Self>,
        serve_alert: &AlertSink,
        webview: &webkit6::WebView,
        origin: &str,
        target: &str,
        resume: String,
    ) {
        let Some(parent) = webview
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok())
        else {
            return;
        };

        let dialog = gtk4::AlertDialog::builder()
            .modal(true)
            .message("¿Seguir esta redirección?")
            .detail(format!("{origin}\n\nquiere llevarte a:\n{target}"))
            .buttons(["Cancelar", "Seguir"])
            .cancel_button(0)
            .default_button(1)
            .build();

        let weak = webview.downgrade();
        let origin = origin.to_string();
        let target = target.to_string();
        let guard = Rc::downgrade(self);
        let serve_alert = Rc::clone(serve_alert);

        dialog.choose(
            Some(&parent),
            None::<&gtk4::gio::Cancellable>,
            move |response| {
                let Some(webview) = weak.upgrade() else {
                    return;
                };
                if matches!(response, Ok(1)) {
                    if let Some(guard) = guard.upgrade() {
                        guard.approved.borrow_mut().insert(target.clone());
                    }
                    webview.evaluate_javascript(
                        &resume,
                        None,
                        None,
                        None::<&gtk4::gio::Cancellable>,
                        |_| {},
                    );
                } else if webview.uri().is_some_and(|uri| uri.starts_with("about:")) {
                    // Las respuestas HTTP con otro origen no pueden mostrarse
                    // en la pestaña, así que la página queda como aviso.
                    serve_alert(alert_page::html(&origin, &target));
                    webview.load_uri(alert_page::URI);
                }
            },
        );
    }
}

fn json_string(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    format!("\"{escaped}\"")
}
