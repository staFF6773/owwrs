use url::Url;

const ALLOWED_SCHEMES: &[&str] = &["http", "https", "file", "about", "data", "view-source"];

pub fn normalize(input: &str, search_template: &str) -> String {
    let input = input.trim();
    if input.is_empty() {
        return "about:blank".to_string();
    }

    if let Ok(parsed) = Url::parse(input)
        && ALLOWED_SCHEMES.contains(&parsed.scheme())
    {
        return parsed.to_string();
    }

    if is_local_host(input) {
        return format!("http://{input}");
    }

    if looks_like_domain(input) {
        return format!("https://{input}");
    }

    let query: String = url::form_urlencoded::byte_serialize(input.as_bytes()).collect();
    search_template.replace("{query}", &query)
}

fn is_local_host(input: &str) -> bool {
    input.starts_with("localhost")
        || input.starts_with("127.")
        || input.starts_with("[::1]")
        || input.starts_with("0.0.0.0")
        || input.starts_with("192.168.")
        || input.starts_with("10.")
}

fn looks_like_domain(input: &str) -> bool {
    !input.contains(char::is_whitespace)
        && input.contains('.')
        && !input.starts_with('.')
        && !input.ends_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = "https://duckduckgo.com/?q={query}";

    #[test]
    fn keeps_explicit_urls() {
        assert_eq!(
            normalize("https://example.com/path?q=1", SEARCH),
            "https://example.com/path?q=1"
        );
        assert_eq!(normalize("about:blank", SEARCH), "about:blank");
    }

    #[test]
    fn upgrades_bare_domains() {
        assert_eq!(normalize("example.com", SEARCH), "https://example.com");
        assert_eq!(
            normalize("example.com/foo", SEARCH),
            "https://example.com/foo"
        );
    }

    #[test]
    fn uses_http_for_local_hosts() {
        assert_eq!(normalize("localhost:3000", SEARCH), "http://localhost:3000");
        assert_eq!(
            normalize("192.168.1.10:8080", SEARCH),
            "http://192.168.1.10:8080"
        );
    }

    #[test]
    fn falls_back_to_search() {
        assert_eq!(
            normalize("hola mundo", SEARCH),
            "https://duckduckgo.com/?q=hola+mundo"
        );
    }

    #[test]
    fn empty_input_is_blank() {
        assert_eq!(normalize("   ", SEARCH), "about:blank");
    }
}
