//! Serves a build of the editor on its own, for the browser check (`packages/web-e2e/scripts/csp-e2e.mjs`) and for a look by
//! hand: `cargo run -p meldframe-http-web --example serve -- --dir apps/web/dist [--listen 127.0.0.1:0] [--https] [--csp TEXT]`.
//! It prints `listening http://ADDRESS` when it is ready. It serves files only; the API is `meldframe-server`.

use meldframe_http_web::{Headers, Site};

fn fail(message: &str) -> ! {
    eprintln!("serve: {message}");
    std::process::exit(2);
}

#[tokio::main]
async fn main() {
    let mut dir = None;
    let mut listen = "127.0.0.1:0".to_string();
    let mut https = false;
    let mut csp = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dir" => dir = args.next(),
            "--listen" => {
                listen = args
                    .next()
                    .unwrap_or_else(|| fail("--listen needs a value"))
            }
            "--https" => https = true,
            "--csp" => csp = args.next(),
            other => fail(&format!("unknown argument {other}")),
        }
    }
    let dir = dir.unwrap_or_else(|| fail("--dir is required"));
    let mut headers = Headers::new(https);
    if let Some(csp) = csp {
        headers = headers.with_csp(&csp).unwrap_or_else(|e| fail(&e));
    }
    let site = Site::open(&dir, headers).unwrap_or_else(|e| fail(&e.to_string()));
    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .unwrap_or_else(|e| fail(&format!("cannot listen on {listen}: {e}")));
    let address = listener
        .local_addr()
        .unwrap_or_else(|e| fail(&e.to_string()));
    println!("listening http://{address}");
    axum::serve(listener, site.router())
        .await
        .unwrap_or_else(|e| fail(&e.to_string()));
}
