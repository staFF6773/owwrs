pub(super) fn error_page(uri: &str, message: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Error de carga</title>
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
  <h1>No se pudo cargar la página</h1>
  <p class="hint">{message}</p>
  <p><code>{uri}</code></p>
  <p class="hint">Comprueba la dirección y tu conexión, o pulsa Atrás para volver.</p>
</main>
</body>
</html>"#,
        message = html_escape(message),
        uri = html_escape(uri),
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
