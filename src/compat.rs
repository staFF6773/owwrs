use std::path::Path;

use tracing::{info, warn};

const NV_DECODERS: &[&str] = &[
    "nvav1dec",
    "nvh264dec",
    "nvh264sldec",
    "nvh265dec",
    "nvh265sldec",
    "nvjpegdec",
    "nvmpeg2videodec",
    "nvmpeg4videodec",
    "nvmpegvideodec",
    "nvvp8dec",
    "nvvp8sldec",
    "nvvp9dec",
    "nvvp9sldec",
];

const RENDERER_OVERRIDES: &[&str] = &[
    "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "WEBKIT_DMABUF_RENDERER_DISABLE_GBM",
    "WEBKIT_DISABLE_COMPOSITING_MODE",
];

pub fn apply() {
    configure_tls();
    apply_video_compat();
}

/// Hace que TLS funcione también sin `nix develop`: busca la extensión GNUTLS
/// de GIO y los certificados del sistema cuando el entorno no los define.
fn configure_tls() {
    if std::env::var_os("SSL_CERT_FILE").is_none() {
        let candidates = [
            "/etc/ssl/certs/ca-certificates.crt",
            "/etc/ssl/certs/ca-bundle.crt",
            "/etc/pki/tls/certs/ca-bundle.crt",
        ];
        if let Some(cert) = candidates.iter().find(|path| Path::new(path).exists()) {
            // SAFETY: se ejecuta antes de crear hilos y solo toca el entorno.
            unsafe { std::env::set_var("SSL_CERT_FILE", cert) };
            info!("SSL_CERT_FILE={cert}");
        } else {
            warn!("no se encontró el almacén de certificados TLS del sistema");
        }
    }

    let modules = find_gnutls_modules();
    if modules.is_empty() {
        warn!("no se encontró la extensión TLS de GIO (glib-networking)");
        return;
    }

    let joined = std::env::join_paths(modules).unwrap_or_default();
    // SAFETY: se ejecuta antes de que GIO cargue sus extensiones.
    unsafe { std::env::set_var("GIO_EXTRA_MODULES", &joined) };
    info!("GIO_EXTRA_MODULES={}", joined.to_string_lossy());
}

/// `GIO_EXTRA_MODULES` solo se lee al arrancar, así que además del valor
/// heredado buscamos `glib-networking` junto a lo que haya en el `PATH`.
fn find_gnutls_modules() -> Vec<std::path::PathBuf> {
    let inherited = std::env::var_os("GIO_EXTRA_MODULES")
        .map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .unwrap_or_default();
    let from_path = std::env::var_os("PATH")
        .map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|dir| dir.parent().map(|prefix| prefix.join("lib/gio/modules")));

    let mut dirs: Vec<_> = inherited
        .into_iter()
        .chain(from_path)
        .filter(|dir| dir.join("libgiognutls.so").exists())
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

fn apply_video_compat() {
    if is_disabled("OWWRS_COMPAT") {
        info!("compatibilidad de vídeo desactivada por OWWRS_COMPAT");
        return;
    }

    if !is_nvidia() {
        return;
    }

    info!("GPU NVIDIA detectada; aplicando ajustes de compatibilidad");
    apply_renderer_workaround();
    apply_software_video_workaround();
}

fn is_nvidia() -> bool {
    Path::new("/sys/module/nvidia").exists() || Path::new("/proc/driver/nvidia/version").exists()
}

fn is_disabled(name: &str) -> bool {
    matches!(
        std::env::var(name).ok().as_deref().map(str::trim),
        Some("0" | "false" | "off" | "no")
    )
}

fn is_truthy(value: &str) -> bool {
    !matches!(value.trim(), "" | "0" | "false" | "off" | "no")
}

fn apply_renderer_workaround() {
    if let Some((name, value)) = renderer_override() {
        if name == "WEBKIT_DISABLE_DMABUF_RENDERER" && is_truthy(&value) {
            warn!(
                "{name}={value} puede cerrar WebKitGTK >= 2.52; usa \
                 WEBKIT_DMABUF_RENDERER_FORCE_SHM=1"
            );
        }
        info!("workaround de renderizado omitido: {name}={value}");
        return;
    }

    set_var("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1");
    info!("WEBKIT_DMABUF_RENDERER_FORCE_SHM=1");
}

fn renderer_override() -> Option<(&'static str, String)> {
    for name in RENDERER_OVERRIDES {
        let Ok(value) = std::env::var(name) else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        if *name == "WEBKIT_DMABUF_RENDERER_FORCE_SHM" || is_truthy(value) {
            return Some((name, value.to_string()));
        }
    }
    None
}

fn apply_software_video_workaround() {
    if is_disabled("OWWRS_SOFTWARE_VIDEO") {
        info!("decodificación hardware conservada por OWWRS_SOFTWARE_VIDEO");
        return;
    }

    let existing = std::env::var("GST_PLUGIN_FEATURE_RANK").ok();
    let merged = merge_decoder_ranks(existing.as_deref());
    set_var("GST_PLUGIN_FEATURE_RANK", &merged);
    info!("decodificadores NVIDIA degradados para evitar vídeo verde");
    apply_gl_sink_workaround();
}

fn apply_gl_sink_workaround() {
    let disable = std::env::var("WEBKIT_GST_DISABLE_GL_SINK").ok();
    let custom = std::env::var("WEBKIT_GST_CUSTOM_VIDEO_SINK").ok();
    if !should_disable_gl_sink(disable.as_deref(), custom.as_deref()) {
        info!("sink GL de vídeo conservado por configuración existente");
        return;
    }

    set_var("WEBKIT_GST_DISABLE_GL_SINK", "1");
    info!("WEBKIT_GST_DISABLE_GL_SINK=1");
}

fn should_disable_gl_sink(disable: Option<&str>, custom: Option<&str>) -> bool {
    let configured = |value: Option<&str>| value.is_some_and(|value| !value.trim().is_empty());
    !configured(disable) && !configured(custom)
}

fn merge_decoder_ranks(existing: Option<&str>) -> String {
    let mut entries: Vec<String> = existing
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_string)
        .collect();

    let user_decoders: Vec<String> = entries
        .iter()
        .filter_map(|entry| entry.split(':').next().map(str::to_string))
        .collect();

    for decoder in NV_DECODERS {
        if !user_decoders.iter().any(|entry| entry == decoder) {
            entries.push(format!("{decoder}:0"));
        }
    }

    entries.join(",")
}

fn set_var(name: &str, value: &str) {
    // SAFETY: se ejecuta en el hilo principal antes de inicializar GTK/WebKit.
    unsafe { std::env::set_var(name, value) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_nvidia_decoders_without_ranks() {
        let ranks = merge_decoder_ranks(None);
        assert!(ranks.split(',').any(|entry| entry == "nvh264dec:0"));
        assert!(ranks.split(',').any(|entry| entry == "nvh265dec:0"));
    }

    #[test]
    fn preserves_existing_entries_and_user_ranks() {
        let ranks = merge_decoder_ranks(Some("avdec_h264:MAX, nvh264dec:257"));
        let entries: Vec<&str> = ranks.split(',').collect();
        assert!(entries.contains(&"avdec_h264:MAX"));
        assert!(entries.contains(&"nvh264dec:257"));
        assert!(!entries.contains(&"nvh264dec:0"));
        assert!(entries.contains(&"nvh265dec:0"));
    }

    #[test]
    fn ignores_empty_rank_entries() {
        let ranks = merge_decoder_ranks(Some(" , "));
        assert!(!ranks.starts_with(','));
        assert!(ranks.contains("nvh264dec:0"));
    }

    #[test]
    fn recognizes_boolean_values() {
        assert!(!is_truthy("0"));
        assert!(!is_truthy("false"));
        assert!(!is_truthy("off"));
        assert!(is_truthy("1"));
    }

    #[test]
    fn disables_gl_sink_when_not_configured() {
        assert!(should_disable_gl_sink(None, None));
        assert!(should_disable_gl_sink(Some("  "), Some("")));
    }

    #[test]
    fn preserves_user_gl_sink_and_custom_sink() {
        assert!(!should_disable_gl_sink(Some("0"), None));
        assert!(!should_disable_gl_sink(Some("1"), None));
        assert!(!should_disable_gl_sink(None, Some("glimagesink")));
    }
}
