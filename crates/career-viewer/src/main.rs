//! Browse the Independent Training careers the plugin exports.
//!
//! ```text
//! cargo run -p career-viewer
//! → http://127.0.0.1:4173
//! ```
//!
//! # Why this is a crate and not the Node app it replaces
//!
//! The rank ladder, the stat-rank sprites, the career calendar and the
//! condition names all already existed in Rust, tested by this workspace's CI.
//! A viewer in another language meant a second hand-written copy of those
//! tables that nothing checked and that would drift the first time a condition
//! id was added. They live in `honse-career-meta` now and both readers share
//! them, which is the actual reason this moved — not tidiness about languages.
//!
//! It is deliberately outside `default-members`, so `cargo build --release` —
//! what the deploy script runs — never compiles a web stack to ship a plugin.
//!
//! # Where the art and names come from
//!
//! hakuraku.moe. Pages link straight to its images, and its `umdb.json` is
//! downloaded once a day into a local cache for the name lookups. Nothing from
//! that site is checked in, and no checkout of it is needed.
//!
//! # Configuration
//!
//! - `CAREERS_DIR` — where the plugin wrote exports
//! - `HAKURAKU_URL` — the site to take art and names from, for a mirror
//! - `PORT`

mod assets;
mod career;
mod umdb;
mod view;

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;

use assets::Assets;

struct App {
    /// Every directory careers are read from, in priority order: the current
    /// one first, then the folder older builds wrote to.
    careers_dirs: Vec<PathBuf>,
    assets: Assets,
    umdb: umdb::Umdb,
}

#[tokio::main]
async fn main() {
    let careers_dirs = env_path("CAREERS_DIR").map_or_else(default_careers_dirs, |dir| vec![dir]);
    let base = std::env::var("HAKURAKU_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Assets::DEFAULT_BASE.to_string());
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4173);

    // Say what is missing at startup rather than rendering an empty page and
    // leaving someone to guess where it looked.
    if !careers_dirs.iter().any(|d| d.is_dir()) {
        eprintln!(
            "note: no careers directory at {} (set CAREERS_DIR)",
            careers_dirs[0].display()
        );
    }

    // Names are a convenience, so no database — offline on a first run, say —
    // degrades to raw ids rather than refusing to start.
    let cache = umdb::default_cache();
    let umdb = umdb::Umdb::fetch(&base, &cache).unwrap_or_else(|| {
        eprintln!("note: no umdb available; ids will show unresolved");
        umdb::Umdb::empty()
    });

    let app = Arc::new(App {
        careers_dirs,
        assets: Assets::new(&base),
        umdb,
    });

    let router = Router::new()
        .route("/", get(index))
        .route("/career/{file}", get(detail))
        .route("/raw/{file}", get(raw))
        .with_state(Arc::clone(&app));

    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("cannot listen on {addr}: {e}");
            std::process::exit(1);
        }
    };
    println!("career-viewer → http://{addr}");
    for (i, dir) in app.careers_dirs.iter().enumerate() {
        let label = if i == 0 { "careers:" } else { "         " };
        println!(
            "  {label} {}{}",
            dir.display(),
            if i == 0 { "" } else { " (older builds)" }
        );
    }
    println!("  art:     {}", app.assets.base());
    if !app.umdb.is_empty() {
        println!("  names:   {} (delete to refresh)", cache.display());
    }
    if let Err(e) = axum::serve(listener, router).await {
        eprintln!("server stopped: {e}");
    }
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

/// Where the plugin wrote exports by default — the viewer reads them with the
/// same rule, from the shared crate, so the two cannot disagree.
///
/// The old `SavedIdleCareers` folder comes along behind it: the export folder
/// moved, nothing moved the files that were already in it, and a run someone
/// saved last month should not vanish from the list because of a rename.
fn default_careers_dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return vec![PathBuf::from("idle-careers")];
    };
    vec![
        honse_career_meta::idle_careers_dir(&home),
        honse_career_meta::legacy_saved_careers_dir(&home),
    ]
}

async fn index(State(app): State<Arc<App>>) -> Response {
    let entries = career::list(&app.careers_dirs, &app.umdb);
    Html(view::index(&entries, &app.assets, &app.careers_dirs[0]).into_string()).into_response()
}

async fn detail(State(app): State<Arc<App>>, UrlPath(file): UrlPath<String>) -> Response {
    let Some(doc) = load(&app, &file) else {
        return not_found(&file);
    };
    let parsed = career::parse(&file, &doc, &app.umdb);
    Html(view::career(&parsed, &app.assets).into_string()).into_response()
}

/// The document as the plugin would write it today — so a pre-format file is
/// served lifted into the envelope, the same as any other.
async fn raw(State(app): State<Arc<App>>, UrlPath(file): UrlPath<String>) -> Response {
    let Some(doc) = load(&app, &file) else {
        return not_found(&file);
    };
    match doc.to_json() {
        Ok(json) => ([(axum::http::header::CONTENT_TYPE, "application/json")], json).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Resolve and read, or `None` — the two failures a caller can do nothing
/// different about, so they collapse into one answer.
fn load(app: &App, file: &str) -> Option<honse_career_meta::CareerDocument> {
    career::read_document(&career::resolve(&app.careers_dirs, file)?)
}

/// One answer for "refused" and "absent" alike.
///
/// Telling them apart would confirm which names exist to anyone poking at the
/// URL, and the honest answer to both is the same: there is no such career.
fn not_found(file: &str) -> Response {
    let body = view::message("No such career", &format!("Nothing readable at {file}.")).into_string();
    (StatusCode::NOT_FOUND, Html(body)).into_response()
}
