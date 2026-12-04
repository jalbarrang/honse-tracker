use std::{collections::HashMap, io::Read};

use serde::Deserialize;

const USER_AGENT: &str = concat!(
    "honse-tracker/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/jalbarrang/honse-tracker; hosted-data)"
);

const MAX_BINARY_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Deserialize, Clone, Debug, Default)]
pub struct HostedManifest {
    #[serde(default)]
    pub generated_at: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub files: HashMap<String, String>,
}

#[derive(Debug)]
pub enum FetchError {
    Http(String),
    Json(String),
    Io(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(s) | Self::Json(s) | Self::Io(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for FetchError {}

pub trait Fetcher: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError>;
}

pub struct UreqFetcher;

impl Fetcher for UreqFetcher {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let res = ureq::Agent::new()
            .get(url)
            .set("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| FetchError::Http(e.to_string()))?;
        let mut buf = Vec::new();
        res.into_reader()
            .take(MAX_BINARY_BYTES)
            .read_to_end(&mut buf)
            .map_err(|e| FetchError::Io(e.to_string()))?;
        Ok(buf)
    }
}

pub fn load_manifest(fetcher: &dyn Fetcher, base: &str) -> Result<HostedManifest, FetchError> {
    let url = format!("{}/manifest.json", base.trim_end_matches('/'));
    let bytes = fetcher.get(&url)?;
    let text = String::from_utf8(bytes).map_err(|e| FetchError::Io(e.to_string()))?;
    serde_json::from_str(&text).map_err(|e| FetchError::Json(e.to_string()))
}

pub fn fetch_snapshot(fetcher: &dyn Fetcher, base: &str, file: &str) -> Result<String, FetchError> {
    let url = format!("{}/{}", base.trim_end_matches('/'), file);
    let bytes = fetcher.get(&url)?;
    let text = String::from_utf8(bytes).map_err(|e| FetchError::Io(e.to_string()))?;
    serde_json::from_str::<serde::de::IgnoredAny>(&text).map_err(|e| FetchError::Json(e.to_string()))?;
    Ok(text)
}

pub fn fetch_snapshot_bytes(fetcher: &dyn Fetcher, base: &str, file: &str) -> Result<Vec<u8>, FetchError> {
    let url = format!("{}/{}", base.trim_end_matches('/'), file);
    fetcher.get(&url)
}
