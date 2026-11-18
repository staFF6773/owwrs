/// Aviso que se pinta sobre la página cuando una redirección lleva a otro
/// sitio.
///
/// No se puede evitar la navegación (WebKitGTK no expone esas navegaciones
/// del documento), así que la tarjeta se muestra en el destino para que el
/// usuario vuelva con «Atrás» o continúe.
pub const SHOW_SCRIPT: &str = r#"
(() => {
  const card = document.createElement('div');
  card.id = 'owwrs-redirect';
  card.setAttribute('role', 'alertdialog');
  card.style.cssText =
    'position:fixed;top:16px;right:16px;max-width:26rem;z-index:2147483647;' +
    'background:#f7f7f7;color:#202020;border:1px solid #8c8c8c;border-radius:3px;' +
    'box-shadow:2px 2px 8px rgba(0,0,0,.35);padding:12px;' +
    'font:10pt "Liberation Sans","DejaVu Sans",sans-serif';

  const title = document.createElement('strong');
  title.textContent = 'Redirección a otro sitio';

  const origin = document.createElement('div');
  origin.textContent = window.__owwrsOrigin || '';
  origin.style.cssText = 'margin-top:8px;word-break:break-all;color:#555';

  const row = document.createElement('div');
  row.style.cssText = 'display:flex;justify-content:flex-end;margin-top:12px';

  const back = document.createElement('button');
  back.textContent = 'Atrás';
  back.style.cssText =
    'font:9pt "Liberation Sans",sans-serif;padding:4px 12px;border:1px solid #8c8c8c;' +
    'border-radius:2px;cursor:pointer;background:#3b7fc4;color:#fff';
  back.onclick = () => history.back();

  const close = document.createElement('button');
  close.textContent = 'Seguir aquí';
  close.style.cssText =
    'font:9pt "Liberation Sans",sans-serif;padding:4px 12px;margin-left:8px;' +
    'border:1px solid #8c8c8c;border-radius:2px;cursor:pointer;background:#f0f0f0';
  close.onclick = () => card.remove();

  row.append(close, back);
  card.append(title, origin, row);
  (document.body || document.documentElement).append(card);
})();
"#;

/// Código que se ejecuta al terminar la carga: comprueba las redirecciones
/// declaradas en el documento y deja la tarjeta lista para mostrarse.
pub const INIT_SCRIPT: &str = r#"
(() => {
  if (window.top !== window) return '';
  const current = location.href;

  // `<meta http-equiv="refresh">` con otro destino.
  const meta = Array.from(document.querySelectorAll('meta[http-equiv]'))
    .find((m) => m.getAttribute('http-equiv').toLowerCase() === 'refresh');
  if (meta) {
    const content = meta.getAttribute('content') || '';
    const match = /url\s*=\s*(.+)$/i.exec(content);
    if (match) {
      try {
        const target = new URL(match[1].trim().replace(/^['"]|['"]$/g, ''), document.baseURI);
        if (target.href !== current) return target.href;
      } catch (_) {}
    }
  }

  // Scripts que redirigen en la propia página.
  for (const script of document.scripts) {
    if (!script.src) continue;
    const text = script.textContent || '';
    const match = /(?:location(?:\.href)?\s*=|location\.(?:assign|replace)\s*\()\s*['"]([^'"]+)['"]/.exec(text);
    if (match) {
      try {
        const target = new URL(match[1], document.baseURI);
        if (target.href !== current) return target.href;
      } catch (_) {}
    }
  }

  return '';
})();
"#;

/// Instrucción para pintar la tarjeta en la página actual.
pub fn show_script(origin: &str) -> String {
    format!(
        "window.__owwrsOrigin = {};{}",
        json_string(origin),
        SHOW_SCRIPT
    )
}

fn json_string(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    format!("\"{escaped}\"")
}
