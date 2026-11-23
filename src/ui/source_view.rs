//! Vista del código fuente de una página.
//!
//! WebKitGTK tiene desactivado `view-source:` en sus builds, así que Owwrs
//! descarga el documento con GIO y lo muestra en una pestaña propia con el
//! código escapado. No reproduce las peticiones de la página.

use gtk4 as gtk;
use gtk4::gio;
use gtk4::prelude::*;
use webkit6::prelude::*;

use super::Ui;

/// Límite para no volcar recursos gigantes (vídeos, bases de datos…).
const MAX_BYTES: i64 = 2 * 1024 * 1024;

impl Ui {
    /// Abre el código fuente de `uri` en una pestaña nueva. Devuelve `false`
    /// si la dirección no se puede consultar de esa forma.
    pub(crate) fn open_source_tab(self: &std::rc::Rc<Self>, uri: &str) -> bool {
        if !is_source_candidate(uri) {
            return false;
        }

        self.add_tab(None);
        let Some(webview) = self.current_webview() else {
            return false;
        };

        show_loading(&webview, uri);
        let file = gio::File::for_uri(uri);
        let weak = std::rc::Rc::downgrade(self);
        let uri = uri.to_string();
        file.load_contents_async(None::<&gio::Cancellable>, move |result| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            match result {
                Ok((contents, _)) => {
                    let bytes = &contents[..contents.len().min(MAX_BYTES as usize)];
                    let text = String::from_utf8_lossy(bytes);
                    let html = source_page(&uri, &text, contents.len() > MAX_BYTES as usize);
                    let bytes = gtk::glib::Bytes::from_owned(html.into_bytes());
                    webview.load_bytes(&bytes, Some("text/html"), Some("utf-8"), None);
                }
                Err(error) => {
                    let html = error_html(&uri, &error.to_string());
                    let bytes = gtk::glib::Bytes::from_owned(html.into_bytes());
                    webview.load_bytes(&bytes, Some("text/html"), Some("utf-8"), None);
                }
            }
            ui.sync();
        });
        true
    }
}

fn is_source_candidate(uri: &str) -> bool {
    ["http://", "https://", "file://"]
        .iter()
        .any(|scheme| uri.starts_with(scheme))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// La pestaña nueva nace en `owwrs://nueva`; se sustituye de inmediato por
/// una página de espera para que no se vea la nueva pestaña mientras se
/// descarga el documento.
fn show_loading(webview: &webkit6::WebView, uri: &str) {
    let html = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Código fuente</title>\
         <body style=\"font-family:sans-serif;padding:18px;color:#333\">\
         Descargando el código de <b>{}</b>…</body>",
        escape(uri)
    );
    let bytes = gtk::glib::Bytes::from_owned(html.into_bytes());
    webview.load_bytes(&bytes, Some("text/html"), Some("utf-8"), None);
}

fn error_html(uri: &str, error: &str) -> String {
    format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Error al leer el código</title>\
         <body style=\"font-family:sans-serif;padding:18px;color:#333\">\
         <h2>No se pudo leer el código fuente</h2>\
         <p><b>{}</b></p><p style=\"color:#777\">{}</p></body>",
        escape(uri),
        escape(error)
    )
}

fn source_page(uri: &str, text: &str, truncated: bool) -> String {
    let note = if truncated {
        "<p class=\"note\">El documento es muy grande; solo se muestran los primeros 2 MB.</p>"
    } else {
        ""
    };
    // Los espacios se conservan con `white-space: pre` y el ajuste de línea se
    // desactiva: el código no se parte como el texto normal.
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <title>Código fuente de {uri_title}</title>\
         <style>\
         html,body{{margin:0;background:#ffffff;color:#202020;}}\
         .bar{{position:sticky;top:0;background:#f0f0f0;border-bottom:1px solid #a2a2a2;\
         padding:5px 8px;font:9pt 'Liberation Sans',sans-serif;color:#444;}}\
         .note{{margin:0;padding:4px 8px;font:8pt sans-serif;color:#a40000;}}\
         pre{{margin:0;padding:10px;font:10pt 'DejaVu Sans Mono',monospace;\
         white-space:pre;overflow:auto;}}\
         </style></head><body>\
         <div class=\"bar\">Código fuente de <b>{uri_esc}</b></div>{note}\
         <pre>{code}</pre></body></html>",
        uri_title = escape(uri),
        uri_esc = escape(uri),
        note = note,
        code = escape(text),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup_from_the_page() {
        let html = source_page("https://example.com/", "<script>alert(1)</script>", false);
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script>alert(1)</script>"));
    }

    #[test]
    fn only_plain_web_records_are_viewable() {
        assert!(is_source_candidate("https://example.com/"));
        assert!(is_source_candidate("file:///tmp/a.html"));
        assert!(!is_source_candidate("owwrs://nueva"));
        assert!(!is_source_candidate("about:blank"));
    }

    #[test]
    fn large_documents_note_the_cut() {
        assert!(source_page("https://a/", "x", true).contains("2 MB"));
        assert!(!source_page("https://a/", "x", false).contains("2 MB"));
    }
}
