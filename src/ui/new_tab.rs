use std::sync::OnceLock;

use gtk4::glib;

/// Dirección interna de la página de nueva pestaña.
pub const URI: &str = "owwrs://nueva";

/// Comprueba si un URI apunta a la página local, aunque WebKit lo
/// canonicalice añadiendo una barra final o un fragmento.
pub fn is_uri(uri: &str) -> bool {
    matches!(
        url::Url::parse(uri),
        Ok(parsed)
            if parsed.scheme() == "owwrs"
                && parsed.host_str() == Some("nueva")
                && (parsed.path().is_empty() || parsed.path() == "/")
    )
}

/// Título y destino de un mosaico.
pub struct Tile {
    pub title: String,
    pub uri: String,
}

/// Página local de nueva pestaña: buscador centrado y mosaicos de sitios
/// conocidos. El formulario lo resuelve Rust (a la misma normalización que la
/// barra de direcciones), así que la página no busca ni contacta con nada.
pub fn page(tiles: &[Tile]) -> String {
    let mut cards = String::new();
    for tile in tiles {
        cards.push_str(&format!(
            r##"<a class="tile" href="{href}" title="{title}">
      <span class="letter">{letter}</span>
      <span class="name">{title}</span>
    </a>
"##,
            href = html_escape(&tile.uri),
            title = html_escape(&tile.title),
            letter = html_escape(&initial(&tile.title)),
        ));
    }

    format!(
        r#"<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Nueva pestaña</title>
<style>
{fonts}  html, body {{
    height: 100%;
    margin: 0;
  }}
  body {{
    background: #ffffff;
    color: #202020;
    font-family: "Fira Sans", "Liberation Sans", "DejaVu Sans", sans-serif;
    display: flex;
    flex-direction: column;
  }}
  main {{
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 5rem 2rem 6rem;
    box-sizing: border-box;
  }}
  .brand {{
    display: flex;
    align-items: center;
    gap: 0.9rem;
    margin-bottom: 1.8rem;
  }}
  .brand-icon {{
    width: 56px;
    height: 56px;
  }}
  .logo {{
    font-size: 2.6rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    color: #2f2f2f;
  }}
  .logo span {{
    color: #f36c21;
  }}
  form {{
    display: flex;
    width: 34rem;
    max-width: 100%;
  }}
  input[type="search"] {{
    flex: 1;
    font: 11pt "Fira Sans", "Liberation Sans", "DejaVu Sans", sans-serif;
    color: #202020;
    background: #ffffff;
    border: 1px solid #8c8c8c;
    border-radius: 2px;
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.15);
    padding: 6px 8px;
    outline: none;
  }}
  input[type="search"]:focus {{
    border-color: #3b7fc4;
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.10), 0 0 0 1px #3b7fc4;
  }}
  button {{
    margin-left: 6px;
    font: 10pt "Fira Sans", "Liberation Sans", "DejaVu Sans", sans-serif;
    color: #202020;
    background-image: linear-gradient(to bottom, #f7f7f7, #dedede);
    border: 1px solid #8c8c8c;
    border-radius: 2px;
    padding: 0 14px;
    cursor: pointer;
  }}
  button:hover {{
    border-color: #6b6b6b;
  }}
  button:active {{
    background-image: linear-gradient(to bottom, #d5d5d5, #c5c5c5);
  }}
  .tiles {{
    display: grid;
    grid-template-columns: repeat(4, 7rem);
    gap: 1rem;
    margin-top: 2.6rem;
  }}
  .tile {{
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 0.8rem 0.4rem;
    border: 1px solid transparent;
    border-radius: 3px;
    color: #202020;
    text-decoration: none;
  }}
  .tile:hover {{
    background: #eef5fc;
    border-color: #b7d0ea;
  }}
  .letter {{
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
    border: 1px solid #b4b4b4;
    border-radius: 2px;
    background-image: linear-gradient(to bottom, #f6f6f6, #e2e2e2);
    box-shadow: inset 0 1px 0 #ffffff, 0 1px 2px rgba(0, 0, 0, 0.15);
    font-size: 1.4rem;
    font-weight: bold;
    color: #444444;
  }}
  .name {{
    margin-top: 0.4rem;
    max-width: 7rem;
    font-size: 9pt;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }}
  footer {{
    padding: 0.6rem 1rem;
    border-top: 1px solid #e0e0e0;
    color: #8a8a8a;
    font-size: 8pt;
    text-align: center;
  }}
</style>
</head>
<body>
<main>
  <div class="brand">
    <img class="brand-icon" src="{icon}" alt="" width="56" height="56">
    <div class="logo">OWW<span>R</span>S</div>
  </div>
  <form id="search">
    <input id="q" type="search" placeholder="Buscar o introducir una dirección" autocomplete="off" spellcheck="false" autofocus>
    <button type="submit">Buscar</button>
  </form>
  <div class="tiles">
{cards}  </div>
</main>
<footer>Los mosaicos vienen de tu historial local; no se envía nada a ningún servidor.</footer>
<script>
(() => {{
  // El buscador no navega ni hace peticiones: entrega el texto a la barra de
  // direcciones de Owwrs, que aplica la misma normalización de siempre.
  const form = document.getElementById('search');
  const input = document.getElementById('q');
  const send = (payload) => window.webkit.messageHandlers.owwrs.postMessage(
    new URLSearchParams(payload).toString()
  );
  form.addEventListener('submit', (event) => {{
    event.preventDefault();
    const value = input.value.trim();
    if (!value) {{
      return;
    }}
    send({{ text: value }});
    input.value = '';
  }});
  // Clic con el botón central en un mosaico: abrir en una pestaña nueva.
  for (const tile of document.querySelectorAll('.tile')) {{
    tile.addEventListener('auxclick', (event) => {{
      if (event.button === 1) {{
        event.preventDefault();
        send({{ open: tile.href }});
      }}
    }});
  }}
  input.focus();
}})();
</script>
</body>
</html>"#,
        fonts = embedded_fonts(),
        icon = brand_icon(),
    )
}

/// Reglas `@font-face` con Fira Sans incrustada para que la página se vea
/// igual en cualquier sistema, sin depender de fuentes instaladas.
fn embedded_fonts() -> &'static str {
    static FONTS: OnceLock<String> = OnceLock::new();
    FONTS.get_or_init(|| {
        let regular = glib::base64_encode(include_bytes!(
            "../../assets/fonts/fira-sans-latin-400.woff2"
        ));
        let semibold = glib::base64_encode(include_bytes!(
            "../../assets/fonts/fira-sans-latin-600.woff2"
        ));
        format!(
            r#"  @font-face {{
    font-family: "Fira Sans";
    font-style: normal;
    font-weight: 400;
    font-display: swap;
    src: url(data:font/woff2;base64,{regular}) format("woff2");
  }}
  @font-face {{
    font-family: "Fira Sans";
    font-style: normal;
    font-weight: 600;
    font-display: swap;
    src: url(data:font/woff2;base64,{semibold}) format("woff2");
  }}
"#
        )
    })
}

/// Icono de Owwrs como data URI para mostrarlo junto al nombre en la página.
fn brand_icon() -> &'static str {
    static ICON: OnceLock<String> = OnceLock::new();
    ICON.get_or_init(|| {
        format!(
            "data:image/png;base64,{}",
            glib::base64_encode(include_bytes!(
                "../../data/icons/hicolor/128x128/apps/owwrs.png"
            ))
        )
    })
}

/// Mientras se escribe en el buscador de la página, la barra de direcciones
/// del navegador muestra el texto. El oyente se captura en la fase de captura
/// y solo escucha el campo `#q` con `isTrusted`, de modo que un sitio cargado
/// en la misma pestaña no pueda escribir en la barra de direcciones.
pub const FORM_SCRIPT: &str = r#"
(() => {
  document.addEventListener('input', (event) => {
    if (event.isTrusted && event.target && event.target.id === 'q') {
      window.webkit.messageHandlers.owwrs.postMessage(
        new URLSearchParams({ edit: event.target.value }).toString()
      );
    }
  }, true);
})();
"#;

fn initial(title: &str) -> String {
    title
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string())
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_titles_and_uris() {
        let tiles = [Tile {
            title: "\"Comillas\" & <etiquetas>".to_string(),
            uri: "https://example.com/?a=1&b=\"2\"".to_string(),
        }];
        let html = page(&tiles);
        assert!(html.contains("&quot;Comillas&quot; &amp; &lt;etiquetas&gt;"));
        assert!(html.contains("https://example.com/?a=1&amp;b=&quot;2&quot;"));
        assert!(html.contains("<span class=\"letter\">&quot;</span>"));
        assert!(!html.contains("<etiquetas>"));
    }

    #[test]
    fn without_tiles_still_has_the_search_form() {
        let html = page(&[]);
        assert!(html.contains("id=\"search\""));
        assert!(html.contains("<div class=\"tiles\">"));
    }

    #[test]
    fn recognises_canonical_new_tab_uris() {
        assert!(is_uri(URI));
        assert!(is_uri("owwrs://nueva/"));
        assert!(is_uri("owwrs://nueva/#search"));
        assert!(!is_uri("owwrs://otra"));
        assert!(!is_uri("https://nueva/"));
    }

    #[test]
    fn embeds_font_and_brand_icon() {
        let html = page(&[]);
        assert!(html.contains("@font-face"));
        assert!(html.contains("font-family: \"Fira Sans\""));
        assert!(html.contains("data:font/woff2;base64,"));
        assert!(html.contains("class=\"brand-icon\""));
        assert!(html.contains("src=\"data:image/png;base64,"));
    }
}
