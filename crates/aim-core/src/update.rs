//! Update sources: a GitHub repository with an asset pattern, or a plain URL.
//! Checking asks the source for its current release; downloading streams it next to
//! the installed file, so the final rename is atomic.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

const USER_AGENT: &str = concat!("aim/", env!("CARGO_PKG_VERSION"));
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(60);
/// The `.upd_info` transport for GitHub releases; the zsync file names the AppImage.
const GITHUB_UPDATE_INFO: &str = "gh-releases-zsync";
const ZSYNC_SUFFIX: &str = ".zsync";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum UpdateSource {
    #[serde(rename_all = "camelCase")]
    Github {
        owner: String,
        repo: String,
        /// `*` and `?` wildcards, matched against the asset file names of the release.
        asset_pattern: String,
    },
    Url {
        url: String,
    },
}

impl UpdateSource {
    /// The source an AppImage declares in its `.upd_info` section, if AIM can use it.
    /// Only `gh-releases-zsync|owner|repo|latest|pattern.zsync` qualifies: a plain `zsync|url`
    /// names the zsync file, and the AppImage URL is inside that file.
    pub fn from_update_info(update_info: &str) -> Option<UpdateSource> {
        let parts: Vec<&str> = update_info.trim().split('|').collect();
        let [transport, owner, repo, tag, pattern] = parts.as_slice() else {
            return None;
        };
        if *transport != GITHUB_UPDATE_INFO
            || *tag != "latest"
            || owner.is_empty()
            || repo.is_empty()
        {
            return None;
        }
        let asset_pattern = pattern.strip_suffix(ZSYNC_SUFFIX).unwrap_or(pattern);
        Some(UpdateSource::Github {
            owner: (*owner).to_owned(),
            repo: (*repo).to_owned(),
            asset_pattern: asset_pattern.to_owned(),
        })
    }

    pub fn validate(&self) -> Result<()> {
        let invalid = |message: &str| Err(Error::InvalidUpdateSource(message.to_owned()));
        match self {
            UpdateSource::Github {
                owner,
                repo,
                asset_pattern,
            } => {
                let is_name = |part: &str| {
                    !part.is_empty()
                        && part.chars().all(|character| {
                            character.is_ascii_alphanumeric() || "-_.".contains(character)
                        })
                };
                if !is_name(owner) || !is_name(repo) {
                    return invalid(
                        "owner and repository must be GitHub names, such as obsidianmd and obsidian-releases",
                    );
                }
                if asset_pattern.trim().is_empty() {
                    return invalid("the asset pattern is empty");
                }
                Ok(())
            }
            UpdateSource::Url { url } if url.starts_with("https://") => Ok(()),
            // Signatures are rarely published, so transport security is all there is.
            UpdateSource::Url { .. } => invalid("the URL must start with https://"),
        }
    }
}

/// What the source offers right now.
#[derive(Debug, Clone)]
pub struct Release {
    /// Compared with [`crate::manifest::InstalledApp::remote_marker`]. `None` when a URL
    /// sends neither ETag nor Last-Modified, so only a download can tell.
    pub marker: Option<String>,
    /// The release tag, shown as the version.
    pub version: Option<String>,
    pub download_url: String,
    pub file_name: String,
    /// Lowercase hex, when the source publishes one.
    pub sha256: Option<String>,
}

pub fn latest_release(source: &UpdateSource) -> Result<Release> {
    match source {
        UpdateSource::Github {
            owner,
            repo,
            asset_pattern,
        } => latest_github_release(owner, repo, asset_pattern),
        UpdateSource::Url { url } => url_release(url),
    }
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    /// `sha256:<hex>`; GitHub computes it for assets uploaded since mid 2025.
    digest: Option<String>,
}

/// `/releases/latest` skips drafts and prereleases.
fn latest_github_release(owner: &str, repo: &str, asset_pattern: &str) -> Result<Release> {
    let url = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
    let mut response = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| http_error(&url, error))?;
    let release: GithubRelease = response
        .body_mut()
        .read_json()
        .map_err(|error| http_error(&url, error))?;
    let names: Vec<&str> = release
        .assets
        .iter()
        .map(|asset| asset.name.as_str())
        .collect();
    let chosen =
        choose_asset(&names, asset_pattern, std::env::consts::ARCH).map_err(|message| {
            Error::NoMatchingAsset(format!("release {}: {message}", release.tag_name))
        })?;
    let asset = &release.assets[chosen];
    Ok(Release {
        marker: Some(release.tag_name.clone()),
        version: Some(release.tag_name),
        download_url: asset.browser_download_url.clone(),
        file_name: asset.name.clone(),
        sha256: asset
            .digest
            .as_deref()
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .map(str::to_lowercase),
    })
}

fn url_release(url: &str) -> Result<Release> {
    let response = agent()
        .head(url)
        .call()
        .map_err(|error| http_error(url, error))?;
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let file_name = url
        .rsplit('/')
        .next()
        .and_then(|name| name.split('?').next())
        .filter(|name| !name.is_empty())
        .unwrap_or("download.AppImage")
        .to_owned();
    Ok(Release {
        marker: header("etag").or_else(|| header("last-modified")),
        version: None,
        download_url: url.to_owned(),
        file_name,
        sha256: None,
    })
}

/// The index of the one asset matching `pattern`. Release patterns often cover every
/// architecture (`App-*.AppImage` matches `App-1.0-arm64.AppImage` too), so names that
/// mention another architecture than `arch` drop out before ambiguity is an error.
fn choose_asset(names: &[&str], pattern: &str, arch: &str) -> std::result::Result<usize, String> {
    let matching: Vec<usize> = (0..names.len())
        .filter(|&index| wildcard_matches(pattern, names[index]))
        .collect();
    if matching.len() == 1 {
        return Ok(matching[0]);
    }
    if matching.is_empty() {
        return Err(format!(
            "no asset matches {pattern}; assets: {}",
            names.join(", ")
        ));
    }
    let foreign = foreign_architectures(arch);
    let native: Vec<usize> = matching
        .iter()
        .copied()
        .filter(|&index| {
            let name = names[index].to_lowercase();
            !foreign.iter().any(|marker| name.contains(marker))
        })
        .collect();
    match native.as_slice() {
        [only] => Ok(*only),
        _ => Err(format!(
            "{pattern} matches several assets ({}); make the pattern more specific",
            matching
                .iter()
                .map(|&index| names[index])
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn foreign_architectures(arch: &str) -> &'static [&'static str] {
    match arch {
        "x86_64" => &["arm64", "aarch64", "armhf", "armv7", "i386", "i686"],
        "aarch64" => &["x86_64", "amd64", "x64", "armhf", "armv7", "i386", "i686"],
        _ => &[],
    }
}

/// `*` matches any run of characters, `?` one character; everything else literally.
pub fn wildcard_matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    // Classic greedy matching with backtracking to the last `*`.
    let (mut pattern_index, mut text_index) = (0, 0);
    let mut last_star: Option<(usize, usize)> = None;
    while text_index < text.len() {
        match pattern.get(pattern_index) {
            Some('*') => {
                last_star = Some((pattern_index, text_index));
                pattern_index += 1;
            }
            Some(&character) if character == '?' || character == text[text_index] => {
                pattern_index += 1;
                text_index += 1;
            }
            _ => match last_star {
                Some((star, matched)) => {
                    pattern_index = star + 1;
                    text_index = matched + 1;
                    last_star = Some((star, matched + 1));
                }
                None => return false,
            },
        }
    }
    pattern[pattern_index..]
        .iter()
        .all(|&character| character == '*')
}

/// Streams `url` into `target` and returns its SHA-256 (lowercase hex).
pub fn download(url: &str, target: &Path) -> Result<String> {
    let mut response = agent()
        .get(url)
        .call()
        .map_err(|error| http_error(url, error))?;
    let mut reader = response.body_mut().as_reader();
    let mut file =
        File::create(target).map_err(Error::io(format!("creating {}", target.display())))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(Error::Http {
                    url: url.to_owned(),
                    message: error.to_string(),
                });
            }
        };
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(Error::io(format!("writing {}", target.display())))?;
    }
    file.sync_all()
        .map_err(Error::io(format!("writing {}", target.display())))?;
    Ok(hex(&hasher.finalize()))
}

pub fn sha256_of_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(Error::io(format!("opening {}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => hasher.update(&buffer[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(source) => {
                return Err(Error::Io {
                    context: format!("reading {}", path.display()),
                    source,
                });
            }
        }
    }
    Ok(hex(&hasher.finalize()))
}

/// Removes a half-written download; nothing to do if it is already gone.
pub fn discard(path: &Path) {
    let _ = fs::remove_file(path);
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .build()
        .into()
}

fn http_error(url: &str, error: ureq::Error) -> Error {
    let message = match error {
        // GitHub answers 403 when the hourly limit of 60 anonymous API calls is used up.
        ureq::Error::StatusCode(403) if url.starts_with("https://api.github.com/") => {
            "GitHub refused the request (403); the hourly rate limit may be used up".to_owned()
        }
        ureq::Error::StatusCode(404) => "not found (404)".to_owned(),
        other => other.to_string(),
    };
    Error::Http {
        url: url.to_owned(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_update_info_becomes_a_source() {
        assert_eq!(
            UpdateSource::from_update_info(
                "gh-releases-zsync|obsidianmd|obsidian-releases|latest|Obsidian-*.AppImage.zsync"
            ),
            Some(UpdateSource::Github {
                owner: "obsidianmd".to_owned(),
                repo: "obsidian-releases".to_owned(),
                asset_pattern: "Obsidian-*.AppImage".to_owned(),
            })
        );
        assert_eq!(
            UpdateSource::from_update_info("gh-releases-zsync|a|b|v1.0|x.zsync"),
            None
        );
        assert_eq!(
            UpdateSource::from_update_info("zsync|https://example.com/a.zsync"),
            None
        );
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_matches("App-*.AppImage", "App-1.2.3.AppImage"));
        assert!(wildcard_matches("*", ""));
        assert!(wildcard_matches("a?c*", "abcdef"));
        assert!(wildcard_matches("*x*y", "axbxy"));
        assert!(!wildcard_matches(
            "App-*.AppImage",
            "App-1.2.3.AppImage.zsync"
        ));
        assert!(!wildcard_matches("a?c", "ac"));
    }

    #[test]
    fn prefers_the_native_architecture_when_a_pattern_is_ambiguous() {
        let names = [
            "App-1.0.AppImage",
            "App-1.0-arm64.AppImage",
            "App-1.0.AppImage.zsync",
        ];
        assert_eq!(choose_asset(&names, "App-*.AppImage", "x86_64"), Ok(0));
        assert_eq!(
            choose_asset(&names, "App-*-arm64.AppImage", "x86_64"),
            Ok(1)
        );
        assert!(choose_asset(&names, "Other*", "x86_64").is_err());
        let both = ["App-x86_64.AppImage", "App-amd64.AppImage"];
        assert!(choose_asset(&both, "App-*", "x86_64").is_err());
    }

    #[test]
    fn validates_sources() {
        assert!(
            UpdateSource::Url {
                url: "http://example.com/a".to_owned()
            }
            .validate()
            .is_err()
        );
        assert!(
            UpdateSource::Url {
                url: "https://example.com/a".to_owned()
            }
            .validate()
            .is_ok()
        );
        let github = |owner: &str| UpdateSource::Github {
            owner: owner.to_owned(),
            repo: "repo".to_owned(),
            asset_pattern: "*.AppImage".to_owned(),
        };
        assert!(github("owner").validate().is_ok());
        assert!(github("../x").validate().is_err());
    }
}
