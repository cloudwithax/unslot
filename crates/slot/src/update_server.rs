//! A custom update server: a repository with releases that unslot's updates come from in place of
//! its own, for whoever is working on unslot to try builds on a device. GitHub, Gitea and Forgejo
//! (Codeberg is one), and GitLab all list their releases to anyone who asks.
//!
//! Nothing signs what comes from one, so it is only ever fetched over HTTPS, held to the checksum
//! its release gives, and installed because the person holding the device said to (see
//! `update::unpack`).

use serde_json::Value;

use crate::update::{Asset, Release, REPO};

const GITHUB: &str = "github.com";
const HINT: &str = "Use owner/repo, or an https:// link to a repo";

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Server {
    host: String,
    path: String,
}

impl Server {
    /// Reads `owner/repo`, which is GitHub's, or a link to a repository or a page of it.
    pub fn parse(raw: &str) -> Result<Server, String> {
        let raw = raw.trim();
        let (link, rest) = match raw.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => (true, rest),
            Some(_) => return Err("The link has to start with https://".into()),
            None => (false, raw),
        };
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let mut parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
        let host = match link || parts.len() > 2 {
            true if !parts.is_empty() => parts.remove(0).to_ascii_lowercase(),
            _ => GITHUB.to_string(),
        };
        let host = host.trim_start_matches("www.").to_string();
        // A link to a page of the repository names it first. GitLab's groups nest, so there the
        // repository ends where its pages, under `-`, begin.
        let pages = ["-", "releases", "src", "tree"];
        let end = match host.as_str() {
            GITHUB => 2,
            _ => parts
                .iter()
                .skip(2)
                .position(|p| pages.contains(p))
                .map_or(parts.len(), |i| i + 2),
        };
        parts.truncate(end);
        if let Some(last) = parts.last_mut() {
            *last = last.trim_end_matches(".git");
        }
        let plain = |s: &str, more: &[u8]| {
            !s.is_empty()
                && !s.starts_with('.')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || more.contains(&b))
        };
        if parts.len() < 2
            || !host.contains('.')
            || !plain(&host, b".-:")
            || !parts.iter().all(|p| plain(p, b".-_"))
        {
            return Err(HINT.into());
        }
        let path = parts.join("/");
        if host == GITHUB && path.eq_ignore_ascii_case(REPO) {
            return Err("That is the official server".into());
        }
        Ok(Server { host, path })
    }

    pub fn url(&self) -> String {
        format!("https://{}/{}", self.host, self.path)
    }

    /// What the page calls it: GitHub's go by `owner/repo`, as they can be typed.
    pub fn label(&self) -> String {
        match self.host.as_str() {
            GITHUB => self.path.clone(),
            host => format!("{host}/{}", self.path),
        }
    }

    /// Where its newest release may be listed. Another host does not say which software it runs,
    /// so Gitea's address is tried and then GitLab's. The list has pre-releases, which `latest`
    /// leaves out, and a build to try is usually one.
    pub fn listings(&self) -> Vec<String> {
        let Server { host, path } = self;
        if host == GITHUB {
            return vec![format!(
                "https://api.github.com/repos/{path}/releases?per_page=1"
            )];
        }
        vec![
            format!("https://{host}/api/v1/repos/{path}/releases?limit=1"),
            format!(
                "https://{host}/api/v4/projects/{}/releases?per_page=1",
                path.replace('/', "%2F")
            ),
        ]
    }
}

/// The newest release in any of their listings; `Ok(None)` when the repository has none.
pub fn newest(text: &str) -> Result<Option<Release>, String> {
    let unread = || "that is not a list of releases".to_string();
    let list: Value = serde_json::from_str(text).map_err(|_| unread())?;
    let Some(release) = list.as_array().ok_or_else(unread)?.first() else {
        return Ok(None);
    };
    let text = |v: &Value| v.as_str().map(str::to_string);
    let tag = text(&release["tag_name"]).ok_or_else(unread)?;
    // The tag names files at the card's root.
    if !tag
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b))
    {
        return Err(format!("{tag} is not a version unslot can install"));
    }
    // GitLab keeps the files a release has as links, and says neither size nor checksum.
    let files = release["assets"]
        .as_array()
        .or_else(|| release["assets"]["links"].as_array());
    let assets = files
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let url = ["browser_download_url", "direct_asset_url", "url"]
                .iter()
                .find_map(|k| text(&a[*k]))?;
            Some(Asset {
                name: text(&a["name"])?,
                url: Some(url).filter(|u| u.starts_with("https://"))?,
                size: a["size"].as_u64().unwrap_or(0),
                sha256: text(&a["digest"])
                    .and_then(|d| Some(d.strip_prefix("sha256:")?.to_ascii_lowercase())),
            })
        })
        .collect();
    let body = text(&release["body"])
        .or_else(|| text(&release["description"]))
        .unwrap_or_default();
    Ok(Some(Release { tag, body, assets }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(raw: &str) -> Result<String, String> {
        Server::parse(raw).map(|s| s.url())
    }

    #[test]
    fn a_repository_is_read_from_its_name_or_a_link_to_it() {
        for raw in [
            "dev/unslot",
            " dev/unslot ",
            "github.com/dev/unslot",
            "https://github.com/dev/unslot.git",
            "https://www.github.com/dev/unslot/releases/tag/v1",
            "HTTPS://GitHub.com/dev/unslot/",
        ] {
            assert_eq!(url(raw).unwrap(), "https://github.com/dev/unslot", "{raw}");
        }
        for (raw, want) in [
            ("codeberg.org/dev/unslot", "https://codeberg.org/dev/unslot"),
            (
                "https://git.example.org:3000/dev/unslot/releases",
                "https://git.example.org:3000/dev/unslot",
            ),
            (
                "https://gitlab.com/group/sub/unslot/-/releases",
                "https://gitlab.com/group/sub/unslot",
            ),
        ] {
            assert_eq!(url(raw).unwrap(), want);
            assert_eq!(url(want).unwrap(), want, "it does not read back");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for raw in [
            "",
            "unslot",
            "http://github.com/dev/unslot",
            "ftp://example.org/dev/unslot",
            "https://example.org",
            "https://example.org/files",
            "https://user@example.org/dev/unslot",
            "https://localhost/dev/unslot",
            "dev/un slot",
            "../unslot",
            "https://example.org/dev/$(reboot)",
        ] {
            assert!(url(raw).is_err(), "{raw} was taken");
        }
        assert_eq!(
            url("https://github.com/CloudWithAx/unslot").unwrap_err(),
            "That is the official server"
        );
    }

    #[test]
    fn each_hosts_listing_reads_into_its_newest_release() {
        // Trimmed from what GitHub, Codeberg and GitLab answer.
        let github = format!(
            r#"[{{"tag_name":"v2.0.0-dev.1","prerelease":true,"body":"Notes","assets":[{{"url":"https://api.github.com/x/1","name":"a.pak","uploader":{{"url":"https://api.github.com/u"}},"size":5,"digest":"sha256:{}","browser_download_url":"https://github.com/d/u/a.pak"}}]}}]"#,
            "AB".repeat(32)
        );
        let r = newest(&github).unwrap().unwrap();
        assert_eq!((r.tag.as_str(), r.body.as_str()), ("v2.0.0-dev.1", "Notes"));
        assert_eq!(r.assets[0].url, "https://github.com/d/u/a.pak");
        assert_eq!(r.assets[0].size, 5);
        assert_eq!(r.assets[0].sha256, Some("ab".repeat(32)));

        let gitea = r#"[{"tag_name":"v17","body":"","assets":[{"id":1,"name":"a.pak","size":7,"browser_download_url":"https://codeberg.org/a.pak","type":"attachment"},{"name":"b.pak","size":7,"browser_download_url":"file:///etc/passwd"}]}]"#;
        let r = newest(gitea).unwrap().unwrap();
        assert_eq!(r.assets.len(), 1, "a file not on the web was taken");
        assert_eq!((r.assets[0].size, &r.assets[0].sha256), (7, &None));

        let gitlab = r#"[{"tag_name":"v1.1","description":"Notes","assets":{"count":1,"sources":[{"format":"zip","url":"https://gitlab.com/s.zip"}],"links":[{"id":1,"name":"a.pak","url":"https://gitlab.com/api/a%2Epak","direct_asset_url":"https://gitlab.com/downloads/a.pak"}]}}]"#;
        let r = newest(gitlab).unwrap().unwrap();
        assert_eq!(r.body, "Notes");
        assert_eq!(r.assets[0].name, "a.pak");
        assert_eq!(r.assets[0].url, "https://gitlab.com/downloads/a.pak");
    }

    #[test]
    fn a_repository_with_no_releases_and_a_page_that_is_no_listing_differ() {
        assert_eq!(newest("[]"), Ok(None));
        assert!(newest("<html>").is_err());
        assert!(newest(r#"{"message":"Not Found"}"#).is_err());
        assert!(newest(r#"[{"tag_name":"../../etc","assets":[]}]"#).is_err());
    }
}
