use url::{Origin, Url};

/// Indica si el destino pertenece al mismo sitio que la página actual. Las
/// páginas sin un origen HTTP propio nunca se consideran el mismo sitio.
pub fn same_origin(from: &str, to: &str) -> bool {
    let (Ok(from), Ok(to)) = (Url::parse(from), Url::parse(to)) else {
        return true;
    };
    matches!(from.origin(), Origin::Tuple(..)) && from.origin() == to.origin()
}

pub fn is_redirect_status(status: u32) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_scheme_host_and_port() {
        assert!(same_origin("https://a.example/x", "https://a.example/y"));
        assert!(!same_origin("https://a.example", "https://b.example"));
        assert!(!same_origin("http://a.example", "https://a.example"));
        assert!(!same_origin("https://a.example", "https://a.example:8443"));
    }

    #[test]
    fn pages_without_origin_never_match() {
        assert!(!same_origin("about:blank", "https://a.example"));
        assert!(!same_origin("about:owwrs-interstitial", "https://a.example"));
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
}
