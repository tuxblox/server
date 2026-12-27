#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Route(&'static str),
    Forbidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
}

impl Method {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Method> {
        match raw {
            // HEAD has the same response as GET for all endpoints.
            "GET" | "HEAD" => Some(Method::Get),
            "POST" => Some(Method::Post),
            "PUT" => Some(Method::Put),
            _ => None,
        }
    }
}

struct Allow {
    method: Method,
    path: &'static str,
    handler: &'static str,
}

pub struct Table {
    host: &'static str,
    allows: Vec<Allow>,
}

impl Table {
    #[must_use]
    pub fn new(host: &'static str) -> Self {
        Table { host, allows: Vec::new() }
    }

    #[must_use]
    pub fn get(mut self, path: &'static str, handler: &'static str) -> Self {
        self.allows.push(Allow { method: Method::Get, path, handler });
        self
    }

    #[must_use]
    pub fn post(mut self, path: &'static str, handler: &'static str) -> Self {
        self.allows.push(Allow { method: Method::Post, path, handler });
        self
    }

    #[must_use]
    pub fn decide(&self, method: &str, path: &str, host: &str) -> Decision {
        if host != self.host {
            return Decision::Forbidden;
        }
        let Some(method) = Method::parse(method) else {
            return Decision::Forbidden;
        };
        let path = normalise(path);
        for allow in &self.allows {
            if allow.path == path && allow.method == method {
                return Decision::Route(allow.handler);
            }
        }
        Decision::Forbidden
    }
}

/// A trailing slash is the only normalisation ("/history/" is "/history").
fn normalise(path: &str) -> &str {
    match path.strip_suffix('/') {
        Some(stripped) if !stripped.is_empty() => stripped,
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deploy_table() -> Table {
        Table::new("deploy.tuxblox.net")
            .get("/history", "history")
            .get("/v3/health", "health")
            .post("/v3/deploy-version", "deploy_version")
            .post("/v3/deploy-event", "deploy_event")
    }

    #[test]
    fn an_allowed_request_routes() {
        let t = deploy_table();
        assert_eq!(t.decide("GET", "/history", "deploy.tuxblox.net"), Decision::Route("history"));
        assert_eq!(t.decide("POST", "/v3/deploy-event", "deploy.tuxblox.net"),
                   Decision::Route("deploy_event"));
    }

    #[test]
    fn head_is_accepted_wherever_get_is() {
        let t = deploy_table();
        assert_eq!(t.decide("HEAD", "/history", "deploy.tuxblox.net"), Decision::Route("history"));
    }

    #[test]
    fn a_trailing_slash_is_the_only_normalisation() {
        let t = deploy_table();
        assert_eq!(t.decide("GET", "/history/", "deploy.tuxblox.net"), Decision::Route("history"));
        // Not a general cleanup. A double slash is not this path.
        assert_eq!(t.decide("GET", "//history", "deploy.tuxblox.net"), Decision::Forbidden);
    }

    #[test]
    fn an_unknown_path_is_the_one_403() {
        let t = deploy_table();
        assert_eq!(t.decide("GET", "/nope", "deploy.tuxblox.net"), Decision::Forbidden);
    }

    #[test]
    fn a_child_of_a_real_path_is_the_one_403() {
        let t = deploy_table();
        assert_eq!(t.decide("GET", "/history/2026", "deploy.tuxblox.net"), Decision::Forbidden);
        assert_eq!(t.decide("GET", "/v3/health/live", "deploy.tuxblox.net"), Decision::Forbidden);
    }

    #[test]
    fn a_real_path_with_the_wrong_method_is_the_one_403_not_a_405() {
        let t = deploy_table();
        // axum answers 405 here and attaches Allow. Both say the path exists.
        assert_eq!(t.decide("POST", "/history", "deploy.tuxblox.net"), Decision::Forbidden);
        assert_eq!(t.decide("GET", "/v3/deploy-version", "deploy.tuxblox.net"), Decision::Forbidden);
    }

    #[test]
    fn a_host_that_is_not_this_service_is_the_one_403() {
        let t = deploy_table();
        assert_eq!(t.decide("GET", "/history", "setup.tuxblox.net"), Decision::Forbidden);
        assert_eq!(t.decide("GET", "/history", "example.com"), Decision::Forbidden);
    }

    #[test]
    fn a_method_this_host_does_not_speak_is_the_one_403() {
        let t = deploy_table();
        assert_eq!(t.decide("DELETE", "/history", "deploy.tuxblox.net"), Decision::Forbidden);
    }
}
