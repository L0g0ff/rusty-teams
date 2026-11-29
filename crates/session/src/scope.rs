use std::borrow::Cow;

use url::Url;

use crate::{App, Request};

pub const GRAPH: &str = "https://graph.microsoft.com";
pub const IC3: &str = "https://ic3.teams.office.com";
pub const PRESENCE: &str = "https://presence.teams.microsoft.com";
pub const SPACES: &str = "https://api.spaces.skype.com";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub resource: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub nested_app: Option<NestedApp>,
}

/// An app hosted inside the tab that gets its tokens through the tab's own sign-in (nested app auth).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NestedApp {
    pub client_id: &'static str,
    pub redirect_uri: &'static str,
    pub broker_redirect_uri: &'static str,
}

impl Scope {
    pub fn new(resource: impl Into<Cow<'static, str>>, name: impl Into<Cow<'static, str>>) -> Self {
        Scope {
            resource: resource.into(),
            name: name.into(),
            nested_app: None,
        }
    }

    pub fn for_nested_app(mut self, app: NestedApp) -> Self {
        self.nested_app = Some(app);
        self
    }

    pub(crate) fn nested_app_json(&self) -> serde_json::Value {
        match self.nested_app {
            Some(app) => serde_json::json!({
                "clientId": app.client_id,
                "redirectUri": app.redirect_uri,
                "brokerRedirectUri": app.broker_redirect_uri,
            }),
            None => serde_json::Value::Null,
        }
    }

    pub fn graph(name: impl Into<Cow<'static, str>>) -> Self {
        Scope::new(GRAPH, name)
    }

    /// Checks the destination, not just the audience requested from Entra.
    pub fn allows_http_destination(&self, destination: &str) -> bool {
        https_destination(destination).is_some_and(|url| self.allows_http(&url))
    }

    fn allows_http(&self, url: &Url) -> bool {
        let Some(host) = url.host_str() else {
            return false;
        };
        let path = url.path();
        let teams = App::Teams
            .origins()
            .contains(&url.origin().ascii_serialization().as_str());
        let route = |prefix| teams && path.starts_with(prefix);
        match self.resource.as_ref() {
            GRAPH => host == "graph.microsoft.com",
            IC3 => {
                host == "ic3.teams.office.com"
                    || route("/api/chatsvc/")
                    || route("/registrar/")
                    || route("/trap/tokens")
                    || is_subdomain(host, ".flightproxy.teams.microsoft.com")
                    || is_subdomain(host, ".ng.msg.teams.microsoft.com")
                    || (is_subdomain(host, ".asyncgw.teams.microsoft.com")
                        && (path.starts_with("/urlp/") || path.starts_with("/v1/objects/")))
            }
            SPACES => host == "api.spaces.skype.com" || route("/api/mt/") || route("/api/authsvc/"),
            PRESENCE => host == "presence.teams.microsoft.com",
            "https://chatsvcagg.teams.microsoft.com" => {
                host == "chatsvcagg.teams.microsoft.com" || route("/api/csa/")
            }
            "https://uis.teams.microsoft.com" => {
                host == "uis.teams.microsoft.com" || route("/api/nss/")
            }
            "https://templates.teams.microsoft.com" => {
                host == "templates.teams.microsoft.com" || route("/fabric/")
            }
            "https://substrate.office.com" => host == "substrate.office.com",
            resource => {
                self.name == ".default"
                    && is_subdomain(host, ".sharepoint.com")
                    && resource == url.origin().ascii_serialization()
            }
        }
    }

    pub(crate) fn allows_request(&self, request: &Request) -> bool {
        if request.headers.iter().any(|(name, _)| {
            [
                "host",
                "authorization",
                "proxy-authorization",
                "cookie",
                "x-skypetoken",
            ]
            .iter()
            .any(|reserved| name.eq_ignore_ascii_case(reserved))
        }) {
            return false;
        }
        if request.anonymous {
            return request.signalr.is_none()
                && request.augloop.is_none()
                && request.body_tokens.is_empty();
        }
        if request.signalr.is_some() || request.augloop.is_some() {
            return request.body_tokens.is_empty()
                && match (
                    self.resource.as_ref(),
                    request.signalr.is_some(),
                    request.augloop.is_some(),
                ) {
                    ("https://substrate.office.com/sydney", true, false) => {
                        secure_destination(&request.url, "https")
                            .or_else(|| secure_destination(&request.url, "wss"))
                            .is_some_and(|url| {
                                url.host_str() == Some("substrate.office.com")
                                    && url.path() == "/m365Copilot/Chathub"
                            })
                    }
                    ("https://augloop.office.com/v2", false, true) => {
                        secure_destination(&request.url, "wss").is_some_and(|url| {
                            url.host_str() == Some("augloop.office.com") && url.path() == "/"
                        })
                    }
                    _ => false,
                };
        }
        let Some(url) = https_destination(&request.url) else {
            return false;
        };
        self.allows_http(&url)
            && request.body_tokens.iter().all(|extra| {
                if extra.placeholder.is_empty()
                    || request.body.is_none()
                    || request.body_base64.is_some()
                {
                    return false;
                }
                // These two secondary tokens go in specific Teams request bodies, not to their OAuth resource.
                self.resource == IC3
                    && match (extra.resource.as_str(), extra.scope.as_str()) {
                        (SPACES, "user_impersonation") => {
                            App::Teams
                                .origins()
                                .contains(&url.origin().ascii_serialization().as_str())
                                && url.path().starts_with("/api/chatsvc/")
                                && url.path().ends_with("/invoke")
                        }
                        ("4580fd1d-e5a3-4f56-9ad1-aab0e3bf8f76", "access_recorder_service") => {
                            url.host_str().is_some_and(|host| {
                                is_subdomain(host, ".flightproxy.teams.microsoft.com")
                            })
                        }
                        _ => false,
                    }
            })
    }
}

pub fn https_destination(destination: &str) -> Option<Url> {
    secure_destination(destination, "https")
}

fn secure_destination(destination: &str, scheme: &str) -> Option<Url> {
    let (raw_scheme, rest) = destination.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if !raw_scheme.eq_ignore_ascii_case(scheme)
        || authority.is_empty()
        || authority.contains('@')
        || destination
            .bytes()
            .any(|byte| byte.is_ascii_control() || byte == b'\\')
    {
        return None;
    }
    let url = Url::parse(destination).ok()?;
    (url.host_str().is_some() && url.port().is_none() && url.fragment().is_none()).then_some(url)
}

fn is_subdomain(host: &str, suffix: &str) -> bool {
    host.strip_suffix(suffix).is_some_and(|prefix| {
        prefix.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    })
}

impl std::fmt::Display for Scope {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}/{}", self.resource, self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_resource_and_name() {
        assert_eq!(
            Scope::graph("Chat.Read").to_string(),
            "https://graph.microsoft.com/Chat.Read"
        );
    }

    #[test]
    fn routes_credentials_by_service_and_keeps_anonymous_requests_independent() {
        let graph = Scope::graph("User.Read");
        let ic3 = Scope::new(IC3, "Teams.AccessAsUser.All");
        let spaces = Scope::new(SPACES, "user_impersonation");
        let sharepoint = Scope::new("https://contoso-my.sharepoint.com", ".default");

        assert!(graph.allows_http_destination("https://graph.microsoft.com/v1.0/me"));
        assert!(!graph.allows_http_destination("http://graph.microsoft.com/v1.0/me"));
        assert!(!graph.allows_http_destination("https://graph.microsoft.com:8443/v1.0/me"));
        assert!(!graph.allows_http_destination("https://graph.microsoft.com.invalid/v1.0/me"));
        let chat = "https://teams.cloud.microsoft/api/chatsvc/emea/v1/threads";
        assert!(ic3.allows_http_destination(chat));
        assert!(!spaces.allows_http_destination(chat));
        assert!(
            spaces.allows_http_destination("https://teams.microsoft.com/api/mt/emea/beta/meetings")
        );
        assert!(
            sharepoint
                .allows_http_destination("https://contoso-my.sharepoint.com/_api/v2.1/drives")
        );
        assert!(
            !sharepoint.allows_http_destination("https://other.sharepoint.com/_api/v2.1/drives")
        );
        let mut anonymous =
            Request::anonymous_binary_get("https://example.invalid/image", Vec::new());
        assert!(graph.allows_request(&anonymous));
        anonymous
            .headers
            .push(("Authorization".into(), "not a credential".into()));
        assert!(!graph.allows_request(&anonymous));
    }
}
