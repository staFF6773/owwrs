mod card;
mod cookies;
mod interceptor;
pub mod internal;
mod privacy;
mod redirects;

pub use internal::is_internal;

use std::path::Path;
use std::rc::Rc;

use anyhow::{Context, Result};
use gtk4::glib;
use webkit6::prelude::*;

use crate::config::{Config, CookieMode};
use crate::ui::Ui;

pub use interceptor::Guard;

pub struct Engine {
    session: webkit6::NetworkSession,
    user_agent: Option<String>,
    cookies: Rc<cookies::CookieVault>,
    video_fullscreen: std::cell::Cell<bool>,
    private_mode: bool,
}

impl Engine {
    pub fn new(config: &Config) -> Result<Self> {
        let data_dir = glib::user_data_dir().join("owwrs").join("profile");
        let cache_dir = glib::user_cache_dir().join("owwrs");
        std::fs::create_dir_all(&data_dir)
            .with_context(|| format!("no se pudo crear {}", data_dir.display()))?;
        std::fs::create_dir_all(&cache_dir)
            .with_context(|| format!("no se pudo crear {}", cache_dir.display()))?;
        if let Err(error) = cookies::secure_directory(&data_dir) {
            tracing::warn!("no se pudo restringir el perfil: {error:#}");
        }
        if let Err(error) = cookies::secure_directory(&cache_dir) {
            tracing::warn!("no se pudo restringir la caché: {error:#}");
        }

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

        let cookie_mode = if config.private_mode {
            CookieMode::Session
        } else {
            config.cookie_mode
        };
        let cookie_vault = cookies::CookieVault::open(&data_dir, cookie_mode);

        if let Some(manager) = session.cookie_manager() {
            manager.set_accept_policy(match cookie_mode {
                CookieMode::Disabled => webkit6::CookieAcceptPolicy::Never,
                CookieMode::Persistent | CookieMode::Session => {
                    webkit6::CookieAcceptPolicy::NoThirdParty
                }
            });
            cookie_vault.attach(&manager);
        }

        Ok(Self {
            session,
            user_agent: config.user_agent.clone(),
            cookies: cookie_vault,
            video_fullscreen: std::cell::Cell::new(config.video_fullscreen),
            private_mode: config.private_mode,
        })
    }

    /// Aplica a las pestañas nuevas el cambio de pantalla completa para vídeo.
    pub fn set_video_fullscreen(&self, enabled: bool) {
        self.video_fullscreen.set(enabled);
    }

    pub fn restore_cookies(&self, done: impl FnOnce() + 'static) {
        self.cookies.restore(done);
    }

    pub fn set_cookie_mode(&self, mode: CookieMode) {
        let mode = if self.private_mode {
            CookieMode::Session
        } else {
            mode
        };

        if let Some(manager) = self.session.cookie_manager() {
            manager.set_accept_policy(match mode {
                CookieMode::Disabled => webkit6::CookieAcceptPolicy::Never,
                CookieMode::Persistent | CookieMode::Session => {
                    webkit6::CookieAcceptPolicy::NoThirdParty
                }
            });
        }

        match mode {
            CookieMode::Persistent => self.cookies.set_enabled(true),
            CookieMode::Session => self.cookies.set_enabled(false),
            CookieMode::Disabled => {
                self.cookies.set_enabled(false);
                self.cookies.clear(|| {});
            }
        }
    }

    pub fn clear_cookies(&self, done: impl FnOnce() + 'static) {
        self.cookies.clear(done);
    }

    pub fn create_webview(&self, ui: &Rc<Ui>, redirects: &Rc<Guard>) -> webkit6::WebView {
        let settings = webkit6::Settings::new();
        privacy::apply_settings(&settings, self.user_agent.as_deref());
        settings.set_enable_fullscreen(self.video_fullscreen.get());

        let webview = webkit6::WebView::builder()
            .settings(&settings)
            .network_session(&self.session)
            .user_content_manager(&internal::user_content_manager(ui))
            .build();

        webview.connect_permission_request(|_, request| {
            request.deny();
            true
        });
        webview.connect_show_notification(|_, _| true);

        // Enlaces con `target=_blank` o `window.open`: la política de ventana
        // nueva se atiende aquí (no devolviendo otra webview desde `create`,
        // que deja a WebKit con una `WindowFeatures` vacía y lo aborta). Se
        // ignora y el sitio carga en una pestaña nuestra.
        {
            let weak = Rc::downgrade(ui);
            webview.connect_decide_policy(move |_, decision, kind| {
                if kind != webkit6::PolicyDecisionType::NewWindowAction {
                    return false;
                }
                let Some(ui) = weak.upgrade() else {
                    return false;
                };
                let Some(navigation) = decision.downcast_ref::<webkit6::NavigationPolicyDecision>()
                else {
                    return false;
                };
                let uri = navigation
                    .navigation_action()
                    .and_then(|action| action.request())
                    .and_then(|request| request.uri())
                    .map(|uri| uri.to_string());

                if let Some(uri) = uri.filter(|uri| !uri.is_empty()) {
                    ui.add_tab(Some(&uri));
                } else {
                    Ui::add_tab(&ui, None);
                }
                decision.ignore();
                true
            });
        }

        {
            let weak = Rc::downgrade(ui);
            webview.connect_enter_fullscreen(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.enter_fullscreen();
                }
                true
            });
        }
        {
            let weak = Rc::downgrade(ui);
            webview.connect_leave_fullscreen(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.leave_fullscreen();
                }
                true
            });
        }

        redirects.attach(&webview);
        webview
    }
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
