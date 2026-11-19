use url::Url;

/// Compara por dominio registrable: `www.x.com` y `x.com` son el mismo sitio,
/// `evil.x.com` y `x.com` no lo son cuando se trata de destinos distintos de
/// la página actual. Sin lista de sufijos públicos usamos una heurística.
pub fn same_site(from: &str, to: &str) -> bool {
    let (Ok(from), Ok(to)) = (Url::parse(from), Url::parse(to)) else {
        return true;
    };
    let (Some(from_host), Some(to_host)) = (from.host_str(), to.host_str()) else {
        return true;
    };
    registrable_domain(from_host) == registrable_domain(to_host)
}

fn registrable_domain(host: &str) -> String {
    let labels: Vec<&str> = host.trim_end_matches('.').split('.').collect();
    let keep = match labels.len() {
        0 | 1 => return host.to_ascii_lowercase(),
        2 => 2,
        _ => {
            // `co.uk`, `com.ar`, `gob.es` y similares: dos etiquetas bajo el TLD.
            let second = labels[labels.len() - 2];
            let country = labels[labels.len() - 1].len() == 2;
            if country
                && matches!(
                    second,
                    "co" | "com" | "net" | "org" | "gob" | "gov" | "edu" | "ac"
                )
            {
                3
            } else {
                2
            }
        }
    };
    labels[labels.len() - keep..].join(".").to_ascii_lowercase()
}

pub fn is_redirect_status(status: u32) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// Compara dos URLs ignorando el fragmento, para reconocer el destino de una
/// redirección aunque el navegador añada o quite `#...`.
pub fn same_url(from: &str, to: &str) -> bool {
    let (Ok(mut from), Ok(mut to)) = (Url::parse(from), Url::parse(to)) else {
        return from == to;
    };
    from.set_fragment(None);
    to.set_fragment(None);
    from == to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_site_ignores_www_but_not_subdomains() {
        assert!(same_site(
            "https://www.example.com",
            "https://example.com/x"
        ));
        assert!(same_site(
            "https://a.example.co.uk",
            "https://b.example.co.uk"
        ));
        assert!(same_site(
            "https://example.com",
            "https://visit.example.com"
        ));
        assert!(!same_site("https://example.com", "https://other.net"));
        assert!(!same_site("https://example.com", "https://example.net"));
        assert!(!same_site("https://example.co.uk", "https://example.com"));
    }

    #[test]
    fn same_site_handles_ips_and_local_hosts() {
        assert!(same_site(
            "http://127.0.0.1:8080",
            "http://127.0.0.1:8080/x"
        ));
        assert!(same_site(
            "http://localhost:8080",
            "http://localhost:8080/x"
        ));
        assert!(same_site("http://localhost:8080", "http://localhost:9999"));
    }

    #[test]
    fn recognises_http_redirect_codes() {
        assert!(is_redirect_status(301));
        assert!(is_redirect_status(302));
        assert!(is_redirect_status(303));
        assert!(is_redirect_status(307));
        assert!(is_redirect_status(308));
        assert!(!is_redirect_status(200));
        assert!(!is_redirect_status(304));
    }

    #[test]
    fn same_url_ignores_the_fragment() {
        assert!(same_url(
            "https://example.com/page",
            "https://example.com/page#section"
        ));
        assert!(same_url(
            "https://example.com/page#one",
            "https://example.com/page#two"
        ));
        assert!(!same_url(
            "https://example.com/page",
            "https://example.com/other"
        ));
        assert!(!same_url("about:blank", "https://example.com"));
    }
}
