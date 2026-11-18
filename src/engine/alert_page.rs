pub const SCHEME: &str = "owwrs";
pub const URI: &str = "owwrs://bloqueado/";

pub fn html(origin: &str, target: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Navegación detenida</title>
<style>
  body {{
    background: #f0f0f0;
    color: #202020;
    font-family: "Liberation Sans", "DejaVu Sans", sans-serif;
    margin: 0;
    display: grid;
    place-items: center;
    min-height: 100vh;
  }}
  main {{ max-width: 44rem; padding: 2rem; }}
  h1 {{ font-weight: 600; }}
  code {{ color: #0b57a4; word-break: break-all; }}
  .hint {{ color: #666; }}
</style>
</head>
<body>
<main>
  <h1>Navegación detenida</h1>
  <p><code>{origin}</code></p>
  <p class="hint">intentó redirigirte a</p>
  <p><code>{target}</code></p>
  <p class="hint">Pulsa Atrás para volver a la página anterior.</p>
</main>
</body>
</html>"#,
        origin = html_escape(origin),
        target = html_escape(target),
    )
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
