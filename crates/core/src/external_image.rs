use std::sync::LazyLock;
use std::time::Duration;

use graph::Photo;
use url::Url;

const PROXY_PATH: &str = "/urlp/v1/url/content";
const PROXY_HOST_SUFFIX: &str = chatsvc::links::LINK_PROXY_HOST_SUFFIX;
const GIPHY_HOST: &str = "giphy.com";
const TEAMS_CDN_HOST: &str = chatsvc::teams_cdn::HOST;
const MAX_CARD_ASSET_BYTES: usize = 8 * 1024 * 1024;

/// Only known Teams CDNs may load assets when a card is shown.
pub fn card_asset_url(src: &str) -> Option<Url> {
    let url = Url::parse(src).ok()?;
    (url.scheme() == "https"
        && matches!(url.host_str(), Some(TEAMS_CDN_HOST | "res.cdn.office.net"))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

/// Anonymous fetch, separate from authenticated attachments and public GIFs.
pub async fn download_card_asset(src: &str) -> Option<Photo> {
    static CLIENT: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .ok()
    });
    let url = card_asset_url(src)?;
    let mut response = CLIENT.as_ref()?.get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)?
        .to_str()
        .ok()?
        .split(';')
        .next()?
        .trim()
        .to_owned();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > MAX_CARD_ASSET_BYTES - bytes.len() {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(Photo {
        bytes,
        content_type,
    })
}

/// The direct URL of a GIF or sticker image, `None` when `src` is not one of the known public hosts.
pub fn external_image_url(src: &str) -> Option<String> {
    let url = Url::parse(src).ok()?;
    if is_proxy(&url) {
        let target = url
            .query_pairs()
            .find(|(name, _)| name == "url")
            .map(|(_, value)| value.into_owned())?;
        return direct_url(&Url::parse(&target).ok()?);
    }
    direct_url(&url)
}

pub(crate) fn is_giphy_url(url: &str) -> bool {
    Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(is_giphy_host))
        .unwrap_or(false)
}

fn is_giphy_host(host: &str) -> bool {
    host == GIPHY_HOST
        || host
            .strip_suffix(GIPHY_HOST)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn is_proxy(url: &Url) -> bool {
    url.scheme() == "https"
        && url.path() == PROXY_PATH
        && url
            .host_str()
            .is_some_and(|host| host.ends_with(PROXY_HOST_SUFFIX))
}

fn direct_url(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    let allowed = host == TEAMS_CDN_HOST || is_giphy_host(host);
    (url.scheme() == "https" && allowed).then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_assets_only_use_the_teams_cdns() {
        for url in [
            "https://statics.teams.cdn.office.net/evergreen-assets/image.png",
            "https://res.cdn.office.net/teamsappdata/workflows_largeimage.png",
        ] {
            assert!(card_asset_url(url).is_some(), "{url}");
        }
        for url in [
            "https://example.invalid/tracker.png",
            "https://img.youtube.com/vi/example/maxresdefault.jpg",
            "https://res.cdn.office.net.example.invalid/icon.png",
            "https://res.cdn.office.net@example.invalid/icon.png",
            "https://user@res.cdn.office.net/icon.png",
            "https://res.cdn.office.net:8443/icon.png",
            "http://res.cdn.office.net/icon.png",
            "https://de-prod.asyncgw.teams.microsoft.com/urlp/v1/url/content?url=https://example.invalid",
            "file:///tmp/icon.png",
        ] {
            assert!(card_asset_url(url).is_none(), "{url}");
        }
        let gif = "https://media0.giphy.com/media/abc/giphy.gif";
        assert!(card_asset_url(gif).is_none());
        assert_eq!(external_image_url(gif).as_deref(), Some(gif));
    }

    #[test]
    fn giphy_and_teams_cdn_pass() {
        let giphy = "https://media0.giphy.com/media/abc/giphy.gif";
        assert_eq!(external_image_url(giphy).as_deref(), Some(giphy));
        let sticker = "https://statics.teams.cdn.office.net/evergreen-assets/stickerassets/clippy-250x250/Clippy_HelloThere.gif?v=5";
        assert_eq!(external_image_url(sticker).as_deref(), Some(sticker));
        assert!(external_image_url("https://giphy.com/x.gif").is_some());
    }

    #[test]
    fn proxy_urls_are_unwrapped() {
        let wrapped = "https://de-prod.asyncgw.teams.microsoft.com/urlp/v1/url/content?url=https%3a%2f%2fstatics.teams.cdn.office.net%2fevergreen-assets%2fx.png%3fv%3d5";
        assert_eq!(
            external_image_url(wrapped).as_deref(),
            Some("https://statics.teams.cdn.office.net/evergreen-assets/x.png?v=5")
        );
    }

    #[test]
    fn proxy_of_a_foreign_host_is_rejected() {
        let wrapped = "https://de-prod.asyncgw.teams.microsoft.com/urlp/v1/url/content?url=https%3a%2f%2fevil.example%2fx.png";
        assert_eq!(external_image_url(wrapped), None);
    }

    #[test]
    fn insecure_and_lookalike_hosts_are_rejected() {
        assert_eq!(external_image_url("http://media0.giphy.com/a.gif"), None);
        assert_eq!(
            external_image_url("https://giphy.com.evil.example/a.gif"),
            None
        );
        assert_eq!(external_image_url("https://evilgiphy.com/a.gif"), None);
        assert_eq!(
            external_image_url(
                "https://graph.microsoft.com/v1.0/chats/1/messages/2/hostedContents/3/$value"
            ),
            None
        );
        assert_eq!(external_image_url("not a url"), None);
    }
}
