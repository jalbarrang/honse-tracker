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

    if !careers_dirs.iter().any(|d| d.is_dir()) {
        eprintln!(
            "note: no careers directory at {} (set CAREERS_DIR)",
            careers_dirs[0].display()
        );
    }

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

async fn raw(State(app): State<Arc<App>>, UrlPath(file): UrlPath<String>) -> Response {
    let Some(doc) = load(&app, &file) else {
        return not_found(&file);
    };
    match doc.to_json() {
        Ok(json) => ([(axum::http::header::CONTENT_TYPE, "application/json")], json).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

fn load(app: &App, file: &str) -> Option<honse_career_meta::CareerDocument> {
    career::read_document(&career::resolve(&app.careers_dirs, file)?)
}

fn not_found(file: &str) -> Response {
    let body = view::message("No such career", &format!("Nothing readable at {file}.")).into_string();
    (StatusCode::NOT_FOUND, Html(body)).into_response()
}
