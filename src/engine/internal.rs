use std::rc::Rc;

use crate::ui::{Ui, new_tab};

/// Canal por el que la página de nueva pestaña entrega a Rust el texto que
/// se escribe en su buscador.
const CHANNEL: &str = "owwrs";

/// Gestor de contenido de cada pestaña: canal por el que la página de nueva
/// pestaña entrega lo que escribe el usuario en su buscador.
pub fn user_content_manager(ui: &Rc<Ui>) -> webkit6::UserContentManager {
    let manager = webkit6::UserContentManager::new();
    manager.register_script_message_handler(CHANNEL, None);

    let weak = Rc::downgrade(ui);
    manager.connect_script_message_received(None, move |_, message| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let body = message.to_str();
        match url::form_urlencoded::parse(body.as_bytes()).next() {
            Some((key, value)) if key == "open" && !value.is_empty() => {
                Ui::add_tab(&ui, Some(&value));
            }
            Some((key, value)) if key == "text" && !value.trim().is_empty() => {
                ui.navigate(&value);
            }
            Some((key, value)) if key == "edit" => {
                ui.show_edited_address(&value);
            }
            _ => {}
        }
    });

    let script = webkit6::UserScript::new(
        new_tab::FORM_SCRIPT,
        webkit6::UserContentInjectedFrames::TopFrame,
        webkit6::UserScriptInjectionTime::Start,
        &[],
        &[],
    );
    manager.add_script(&script);

    manager
}

/// El historial no pasa por `owwrs://`.
pub fn is_internal(uri: &str) -> bool {
    uri.starts_with("owwrs://")
}
