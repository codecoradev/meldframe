//! The entry point of the desktop app. It starts the flight recorder, then `rune::App::run` opens the window, or, with Rune's
//! tooling flags (`--snap`, `--tree`), renders headless.
//!
//! It connects to the development server of `just dev` (`MELDFRAME_SERVER`, default `http://127.0.0.1:8080`) as the token in
//! `MELDFRAME_TOKEN` or in the git-ignored `.dev-token` says; the token is never an argument. Without one it opens on an empty
//! file and says why it is not connected.
//!
//! `--support-bundle <file>` writes the support bundle of the flight recorder and exits, with no window (rule D3: the person
//! sends the file). The recorder keeps its runs in `MELDFRAME_FLIGHT_DIR` or the state directory of the system.
//!
//! Not verified: no macOS window was opened (this was written and tested on Linux with no display).

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use meldframe_desktop::flight;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = flight::support_bundle_command(&args) {
        std::process::exit(code);
    }
    let forced = match flight::forced() {
        Ok(forced) => forced,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let recorder = flight::start();
    if let (Some(recorder), Some((kind, text))) = (&recorder, forced) {
        flight::force(recorder, kind, &text);
    }
    let app = rune::App::new(meldframe_desktop::entry_spec(
        false,
        meldframe_desktop::State::from_environment,
    ));
    if let Some(recorder) = &recorder {
        flight::watch_gpu(recorder.clone(), app.handle());
    }
    // `try_run` and not `run`: `run` exits the process when the window cannot start, and the run would have no end.
    let result = app.try_run();
    if let (Some(recorder), Err(e)) = (&recorder, &result) {
        flight::window_failed(recorder, e);
    }
    if let Some(recorder) = &recorder {
        recorder.finish();
    }
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

// The browser shell of the same spec is web-rune's cdylib.
#[cfg(target_arch = "wasm32")]
fn main() {
    unreachable!("the desktop window opens on a native host only");
}
