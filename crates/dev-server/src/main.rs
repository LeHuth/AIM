//! `POST /api/<command>` with a JSON body runs the same command the Tauri app runs.
//! Optionally serves a built frontend, so the UI can be opened in any browser.
//!
//! Usage: dev-server [--port 8807] [--static dist] [--home DIR] [--data DIR]
//! Without --home it installs into the real home folder, like the app does.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use aim_core::{Paths, Session};
use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

const USAGE: &str = "usage: dev-server [--port 8807] [--static dist] [--home DIR] [--data DIR]";
/// The Tauri app's data folder (`dev.aim.manager`), so both see the same manifest.
const DEFAULT_DATA_DIR: &str = ".local/share/dev.aim.manager";

struct Options {
    port: u16,
    static_root: Option<PathBuf>,
    home: Option<PathBuf>,
    data_dir: Option<PathBuf>,
}

fn parse_options() -> Result<Options, String> {
    let mut options = Options {
        port: 8807,
        static_root: None,
        home: None,
        data_dir: None,
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--port" => {
                let value = arguments.next().ok_or("--port needs a value")?;
                options.port = value.parse().map_err(|_| format!("invalid port {value}"))?;
            }
            "--static" => {
                options.static_root =
                    Some(arguments.next().ok_or("--static needs a folder")?.into())
            }
            "--home" => {
                options.home = Some(arguments.next().ok_or("--home needs a folder")?.into())
            }
            "--data" => {
                options.data_dir = Some(arguments.next().ok_or("--data needs a folder")?.into())
            }
            unknown => return Err(format!("unknown argument {unknown}")),
        }
    }
    Ok(options)
}

fn paths(options: &Options) -> aim_core::Result<Paths> {
    match &options.home {
        Some(home) => {
            let data_dir = options
                .data_dir
                .clone()
                .unwrap_or_else(|| home.join(DEFAULT_DATA_DIR));
            Ok(Paths::for_home(home, data_dir))
        }
        None => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or(aim_core::Error::NoHome)?;
            let data_dir = options
                .data_dir
                .clone()
                .unwrap_or_else(|| home.join(DEFAULT_DATA_DIR));
            Paths::from_environment(data_dir)
        }
    }
}

fn main() -> ExitCode {
    let options = match parse_options() {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let session = match paths(&options) {
        Ok(paths) => {
            println!("apps folder: {}", paths.apps_dir.display());
            println!("manifest: {}", paths.manifest_file().display());
            Session::open(paths)
        }
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    let address = format!("127.0.0.1:{}", options.port);
    let server = match Server::http(&address) {
        Ok(server) => server,
        Err(error) => {
            eprintln!("cannot listen on {address}: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("listening on http://{address}");
    for request in server.incoming_requests() {
        let result = if request.url().starts_with("/api/") {
            handle_api(&session, request)
        } else {
            serve_static(options.static_root.as_deref(), request)
        };
        if let Err(error) = result {
            eprintln!("failed to answer request: {error}");
        }
    }
    ExitCode::SUCCESS
}

fn handle_api(session: &Session, mut request: Request) -> std::io::Result<()> {
    if request.method() != &Method::Post {
        return request.respond(json_response(405, &json!({ "error": "use POST" })));
    }
    let command = request.url().trim_start_matches("/api/").to_owned();
    let mut body = String::new();
    request.as_reader().read_to_string(&mut body)?;
    let args: Value = if body.trim().is_empty() {
        Value::Null
    } else {
        match serde_json::from_str(&body) {
            Ok(args) => args,
            Err(error) => {
                return request.respond(json_response(400, &json!({ "error": error.to_string() })));
            }
        }
    };
    let response = match session.handle(&command, args) {
        Ok(value) => json_response(200, &value),
        Err(error) => json_response(422, &json!({ "error": error.to_string() })),
    };
    request.respond(response)
}

fn json_response(status: u16, value: &Value) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_data(value.to_string().into_bytes())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json"))
}

fn serve_static(root: Option<&Path>, request: Request) -> std::io::Result<()> {
    let Some(root) = root else {
        return request
            .respond(Response::from_string("no --static folder given").with_status_code(404));
    };
    let relative = request
        .url()
        .split('?')
        .next()
        .unwrap_or("/")
        .trim_start_matches('/');
    let relative = if relative.is_empty() {
        "index.html"
    } else {
        relative
    };
    let requested = Path::new(relative);
    if requested
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return request.respond(Response::from_string("bad path").with_status_code(400));
    }
    match fs::read(root.join(requested)) {
        Ok(bytes) => {
            let response = Response::from_data(bytes)
                .with_header(header("Content-Type", content_type(requested)));
            request.respond(response)
        }
        Err(_) => request.respond(Response::from_string("not found").with_status_code(404)),
    }
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("static header is valid")
}
