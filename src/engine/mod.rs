mod alert_page;
mod interceptor;
mod privacy;
mod redirects;

use std::path::Path;
use std::rc::Rc;

use anyhow::{Context, Result};
use gtk4::glib;
use webkit6::prelude::*;

use crate::config::Config;

pub use interceptor::Guard;

pub struct Engine {
    session: webkit6::NetworkSession,
    user_agent: Option<String>,
}

impl Engine {
    pub fn new(config: &Config) -> Result<Self> {
        let data_dir = glib::user_data_dir().join("owwrs").join("profile");
        let cache_dir = glib::user_cache_dir().join("owwrs");
        std::fs::create_dir_all(&data_dir)
            .with_context(|| format!("no se pudo crear {}", data_dir.display()))?;
        std::fs::create_dir_all(&cache_dir)
            .with_context(|| format!("no se pudo crear {}", cache_dir.display()))?;

        let session = if config.private_mode {
            webkit6::NetworkSession::new_ephemeral()
        } else {
            webkit6::NetworkSession::new(
                Some(&path_string(&data_dir)),
                Some(&path_string(&cache_dir)),
            )
        };

        session.set_itp_enabled(true);
        session.set_persistent_credential_storage_enabled(false);
        session.set_tls_errors_policy(webkit6::TLSErrorsPolicy::Fail);

        if let Some(cookies) = session.cookie_manager() {
            cookies.set_accept_policy(webkit6::CookieAcceptPolicy::NoThirdParty);
            if !config.private_mode {
                cookies.set_persistent_storage(
                    &path_string(&data_dir.join("cookies.sqlite")),
                    webkit6::CookiePersistentStorage::Sqlite,
                );
            }
        }

        Ok(Self {
            session,
            user_agent: config.user_agent.clone(),
        })
    }

    pub fn create_webview(&self, redirects: &Rc<Guard>) -> webkit6::WebView {
        let settings = webkit6::Settings::new();
        privacy::apply_settings(&settings, self.user_agent.as_deref());

        let webview = webkit6::WebView::builder()
            .settings(&settings)
            .network_session(&self.session)
            .user_content_manager(&webkit6::UserContentManager::new())
            .build();

        webview.connect_permission_request(|_, request| {
            request.deny();
            true
        });
        webview.connect_show_notification(|_, _| true);
        webview.connect_create(|_, _| None);
        redirects.attach(&webview, Rc::new(serve_alert_page));
        webview
    }
}

/// Sirve la página de aviso desde un esquema propio para mostrarla en la
/// pestaña cuando la redirección HTTP ya se ha descartado.
fn serve_alert_page(page: String) {
    let bytes = glib::Bytes::from_owned(page.into_bytes());
    let Some(context) = webkit6::WebContext::default() else {
        return;
    };
    context.register_uri_scheme(
        alert_page::SCHEME,
        move |request| {
            let Some(uri) = request.uri() else {
                return;
            };
            if !uri.as_str().starts_with(alert_page::URI) {
                return;
            }
            let stream = gtk4::gio::MemoryInputStream::from_bytes(&bytes);
            request.finish(&stream, -1, Some("text/html"));
        },
    );
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
