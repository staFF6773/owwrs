# Owwrs

<p align="center">
  <img src="assets/icon.png" alt="Icono de Owwrs" width="192">
</p>

Navegador ligero y nativo para Linux, escrito en Rust. Usa **GTK4** para la
interfaz, con una estética clásica inspirada en **Firefox 33**, y
**WebKitGTK 6.0** como motor web del sistema. No incluye telemetría,
analítica, crash reporting ni actualizaciones automáticas.

## Estado

Base funcional (MVP):

- Ventana nativa con pestañas propias y botón de cerrar.
- Barra de título clásica, barra de navegación y menú hamburguesa.
- Barra de direcciones con normalización, búsqueda y navegación.
- Atrás, adelante, recargar/detener, inicio y progreso de carga.
- Historial local en SQLite con modos persistente, solo sesión y desactivado.
- Atajos de teclado.
- Página local de nueva pestaña con buscador y mosaicos de sitios visitados.
- Aviso de redirecciones automáticas hacia otros sitios.
- Página local de error.
- Configuración TOML en el directorio XDG del usuario.

Pendiente para futuras versiones: marcadores, descargas, bloqueo de anuncios,
modo privado por ventana, lector de PDF y empaquetado Flatpak.

## Redirecciones

Owwrs avisa cuando una redirección automática lleva a otro sitio:

- Respuestas HTTP `301`, `302`, `303`, `307` y `308` de la página principal.
- Redirecciones escritas en JavaScript (`location.href`, `location.assign` y
  `location.replace`).
- `location.replace` con carga automática y `<meta http-equiv="refresh">`.

Las navegaciones dentro del mismo dominio no avisan. Tampoco avisan las
redirecciones que forman parte de una navegación iniciada por el usuario,
como al pulsar un resultado de búsqueda. El aviso aparece como una tarjeta
sobre la página con el origen y botones para volver con **Atrás** o quedarse.
La opción **Avisar de redirecciones a otros sitios** del menú (☰) permite
desactivarlo.

WebKitGTK no permite interceptar las navegaciones que el documento inicia
por JavaScript: no deja redefinir `location`. Por eso, en esos casos la
tarjeta se muestra en el destino en lugar de frenar la carga.

## Cookies

Owwrs no usa el SQLite de cookies de WebKit, porque WebKitGTK no permite
cifrarlo. En modo persistente las cookies viven en memoria y se guardan en
`cookies.enc` con AES-256-GCM. La clave aleatoria de 32 bytes se guarda en
`cookie.key`, junto al perfil. Ambos archivos se escriben de forma atómica con
permisos `0600`; el perfil y la caché se crean con permisos `0700`. Owwrs no
usa el llavero del escritorio (Secret Service, KWallet, GNOME Keyring): el
cifrado funciona igual en cualquier escritorio sin depender de servicios
externos.

- `persistent`: guarda las cookies cifradas y las restaura al iniciar.
- `session`: mantiene las cookies solo en memoria; desaparecen al cerrar.
- `disabled`: rechaza todas las cookies.

El modo se puede cambiar desde el menú (☰) sin reiniciar. **Borrar cookies…**
elimina las de la sesión, el archivo cifrado, la clave y cualquier
`cookies.sqlite` en claro. Al activar el modo persistente por primera vez,
Owwrs importa las cookies de un `cookies.sqlite` anterior y borra el archivo en
claro tras verificar el cifrado.

Owwrs nunca escribe cookies en claro. Las cookies de sesión no se persisten.
Este cifrado protege frente a copias del disco o robos de `cookies.enc`, pero no
frente a malware o a otro proceso que se ejecute como el mismo usuario y pueda
leer `cookie.key`; para eso se recomienda cifrado de disco completo y
aislamiento por usuario. `localStorage` e IndexedDB siguen siendo
responsabilidad de WebKit y no se cifran con este mecanismo.

## Nueva pestaña

Las pestañas nuevas, el botón de inicio y una barra de direcciones vacía
abren `owwrs://nueva`, una página local con la estética de Firefox 33:

- Icono de Owwrs junto al nombre, con Fira Sans incrustada para conservar la
  tipografía de las páginas internas de Firefox 33.
- Campo de búsqueda centrado. Lo que se escribe se vuelca en la barra de
  direcciones y se resuelve con la misma normalización (dirección o
  búsqueda), sin hacer peticiones a ningún servidor.
- Mosaicos con los ocho sitios más visitados del historial local, uno por
  dominio. Si el historial está vacío o desactivado no se muestran.
- Clic con el botón central en un mosaico abre el sitio en una pestaña nueva.

Los mosaicos salen de `history.db`, así que desaparecen con **Borrar
historial…**. La página no se guarda en el historial ni usa cookies.

## Menú contextual

Owwrs sustituye el menú de WebKit por uno propio con la estética de Firefox 33
(fondo gris, borde de un píxel y selección azul). Las opciones aparecen según lo
que haya bajo el puntero:

- **Atrás**, **Adelante** y **Recargar** según el historial de la pestaña.
- Sobre un enlace: abrirlo en una pestaña nueva y copiar su dirección.
- Sobre una imagen o un medio: copiar su dirección.
- Sobre texto o un campo de escritura: copiar, cortar, pegar (solo en campos) y
  seleccionar todo.
- **Ver código fuente** (`view-source:` de la página actual).

No incluye las acciones que exigirían descargar o inspeccionar recursos
("Guardar imagen como…", "Enviar imagen a…"), ni inspección de elementos, que
requiere las herramientas de desarrollo desactivadas por privacidad.

## Requisitos

- Linux con GTK4 >= 4.18 y WebKitGTK 6.0 >= 2.52.
- Rust 1.92 o superior.
- `pkg-config` y las cabeceras de desarrollo de GTK4 y WebKitGTK.
- `glib-networking` para que WebKit pueda usar TLS/HTTPS. Si Owwrs no lo
  encuentra en `GIO_EXTRA_MODULES` ni junto a las herramientas del `PATH`,
  avisa por `stderr` y las páginas HTTPS no cargarán.
- Plugins de GStreamer: `base`, `good`, `bad` y `libav` para reproducir
  vídeo y audio (VP9, Opus, H.264, AAC, Matroska/MP4).

En NixOS se incluye un `flake.nix`. Configura automáticamente
`glib-networking`, `GIO_EXTRA_MODULES` y los certificados TLS:

```bash
nix develop
cargo run
```

En otras distribuciones instala los paquetes equivalentes a:

- `gtk4-devel`
- `webkitgtk6.0-devel`
- `sqlite-devel`
- `glib-networking`
- `gstreamer1.0-plugins-base`
- `gstreamer1.0-plugins-good`
- `gstreamer1.0-plugins-bad`
- `gstreamer1.0-libav`
- `pkg-config`

Después:

```bash
cargo build --release
./target/release/owwrs
```

Para instalarlo en el perfil del usuario:

```bash
install -Dm755 target/release/owwrs ~/.local/bin/owwrs
install -Dm644 data/owwrs.desktop ~/.local/share/applications/owwrs.desktop
for size in 48 64 128 256 512; do
  install -Dm644 "data/icons/hicolor/${size}x${size}/apps/owwrs.png" \
    "$HOME/.local/share/icons/hicolor/${size}x${size}/apps/owwrs.png"
done
gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
```

## Atajos

| Atajo | Acción |
| --- | --- |
| `Ctrl+T` | Nueva pestaña |
| `Ctrl+W` | Cerrar pestaña |
| `Ctrl+L` | Enfocar barra de direcciones |
| `Ctrl+R` / `F5` | Recargar |
| `Esc` | Detener carga |
| `Alt+Izquierda` | Atrás |
| `Alt+Derecha` | Adelante |

## Configuración

Archivo: `$XDG_CONFIG_HOME/owwrs/config.toml` (normalmente
`~/.config/owwrs/config.toml`).

```toml
homepage = "about:blank"
search_engine = "https://duckduckgo.com/?q={query}"
user_agent = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Version/18.0 Safari/537.36"
private_mode = false
history_mode = "persistent"
cookie_mode = "persistent"
block_redirects = true
```

`history_mode` controla qué se guarda del historial:

- `persistent`: guarda las visitas en `$XDG_DATA_HOME/owwrs/history.db`.
- `session`: mantiene el historial solo en memoria; empieza vacío y desaparece
  al cerrar Owwrs.
- `disabled`: no registra ninguna visita.

El modo también se puede cambiar desde el menú (☰) sin reiniciar. La opción
**Borrar historial…** elimina las entradas guardadas y las de la sesión tras
pedir confirmación.

`cookie_mode` controla las cookies con los mismos nombres que `history_mode`
(`persistent`, `session`, `disabled`). En `persistent` se guardan cifradas con
una clave propia de Owwrs; no hace falta ningún llavero del sistema.

`private_mode = true` usa una sesión efímera: no persiste cookies, caché ni
credenciales. Es independiente de `history_mode` y `cookie_mode`.

## Privacidad

- Sin dependencias de analítica ni envío de datos a terceros.
- Registros solo locales, por `stderr`.
- Cookies de terceros bloqueadas y ITP de WebKit activado.
- Cookies persistentes cifradas con AES-256-GCM y clave propia `cookie.key`.
- Perfil y caché con permisos `0700`; cookies y clave con permisos `0600`.
- Aviso de redirecciones automáticas hacia otros sitios.
- Permisos de cámara, micrófono, geolocalización y notificaciones denegados.
- WebRTC, MediaStream y EME/DRM desactivados.
- Sin sugerencias de búsqueda remotas ni autocompletado en red.
- `window.open` bloqueado por defecto.
- TLS con errores de certificado tratados como fallo.

La búsqueda usa DuckDuckGo por defecto (`https://duckduckgo.com/?q={query}`)
y solo se contacta con el sitio que el usuario visita o con el buscador cuando
se introduce una consulta.

## Estructura

```text
assets/
├── icon.png       Icono de origen para la documentación
├── style.css      Estética clásica inspirada en Firefox 33
└── fonts/         Fira Sans (WOFF2) y su licencia OFL para la página local
data/
├── owwrs.desktop  Entrada de escritorio
└── icons/         Iconos instalables en hicolor
src/
├── main.rs        Arranque y logging local
├── app.rs         Aplicación GTK, servicios y carga de estilos
├── compat.rs      Ajustes automáticos para GPUs NVIDIA
├── config.rs      Configuración TOML
├── history.rs     Historial SQLite y modos de guardado
├── url.rs         Normalización de entradas
├── engine/
│   ├── mod.rs       Sesión de WebKit y creación de WebViews
│   ├── internal.rs  Canal del buscador de la nueva pestaña
│   ├── cookies.rs   Almacén cifrado y migración de cookies
│   ├── interceptor.rs Aviso de redirecciones y decisión
│   ├── card.rs      Tarjeta de aviso dentro de la página
│   ├── redirects.rs Comparación de sitios y códigos de redirección
│   └── privacy.rs   Ajustes de privacidad del motor
└── ui/
    ├── mod.rs     Ventana, wiring, atajos y sincronización
    ├── tabs.rs    Pestañas y eventos de WebKit
    ├── menu.rs    Menú, modos de historial y borrado
    ├── context_menu.rs Menú contextual de la página
    ├── widgets.rs Botones e iconos reutilizables
    ├── new_tab.rs Página local de nueva pestaña
    └── error_page.rs Página local de error
```

## Limitaciones conocidas

- WebKitGTK no incluye DRM/Widevine de serie. Los vídeos normales de
  YouTube funcionan con los plugins de GStreamer, pero el contenido
  protegido (películas, alquileres, algunos catálogos) no se reproducirá.
- En GPUs NVIDIA, Owwrs activa automáticamente
  `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1`, `WEBKIT_GST_DISABLE_GL_SINK=1` y usa
  decodificación de vídeo software para evitar ventanas en blanco y vídeo verde.
  El sink GL se desactiva porque WebKitGTK 2.54 renderiza mal los frames NV12
  (H.264/H.265); el vídeo se convierte a BGRA por CPU. `OWWRS_SOFTWARE_VIDEO=0`
  recupera la decodificación hardware y el sink GL (puede reintroducir el verde),
  y `OWWRS_COMPAT=0` desactiva todos los ajustes. Si defines
  `WEBKIT_GST_DISABLE_GL_SINK` o `WEBKIT_GST_CUSTOM_VIDEO_SINK`, Owwrs respeta
  tu valor. No uses `WEBKIT_DISABLE_DMABUF_RENDERER=1` con WebKitGTK >= 2.52:
  puede cerrar la aplicación.
- El sandbox de WebKit necesita `bubblewrap` y namespaces de usuario.
- El cifrado de cookies no depende del llavero del escritorio; la clave vive en
  `cookie.key` con permisos `0600`. `localStorage` e IndexedDB no se cifran.
- `target=_blank` y `window.open` se abren en pestañas nuevas de Owwrs.
  Los sitios pueden pedir pantalla completa (vídeo); se ocultan las barras y
  `Esc` recupera la interfaz. Se puede desactivar en el menú.

## Licencia

MIT. La tipografía Fira Sans incluida en `assets/fonts/` se distribuye bajo
la SIL Open Font License 1.1 (ver `assets/fonts/OFL.txt`).
