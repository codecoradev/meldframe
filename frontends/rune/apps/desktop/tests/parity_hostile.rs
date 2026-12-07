//! Rule U9 through the editor root's window (E8.3.12, the Rune counterpart of `packages/web-panels/scripts/hostile-names-e2e.mjs`): an
//! agent whose actor holds a character outside the BMP writes node names and two mode names that hold a right-to-left override and a
//! zero width space, over the live socket as batches, and the screens that draw them are asked: the Layers row and its label, the
//! Properties name field, the batch summary, the actor of a row, the lane and the touch ring (one name, one colour), the Variables
//! panel and the manage view, the exported text and the report of an import of the app layer, and the page that says a load failed.
//! Nothing here cleans a text: the oracle of what is hidden is `meldframe_text::first_hidden`, and the clean names are the app
//! layer's own. Headless on Linux, the real app layer and the scripted server of `common/server.rs`; no macOS window and no screen
//! reader. The Export dialog's names and files are `parity_export.rs`.
//!
//! Known gaps, each a test or an assertion that fails when the gap closes: no view draws the Export variables dialog, so the exported
//! text is the app layer's state and no screen (`the_exported_text_...`); the shell reads no file, so the note about a chosen file is
//! never on screen and the app layer's name for it is asked through the action (`the_name_of_a_chosen_file_...`); the canvas draws no
//! touch ring (`parity_activity.rs` pins that), so the ring's colour is the app layer's tone and not a pixel; the error page never
//! shows what the server said (the stand-in below says a hostile body and the page words only the status).

use activity_ui_rune::keys::{batch as bk, lane as lk};
use meldframe_app::Action;
use rune::Key;
use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;
use variables_ui_rune::keys;

#[allow(dead_code)]
mod common;
use common::activity::*;
use common::design::*;
use common::server::Server;

const RLO: char = '\u{202e}';
const ZWSP: char = '\u{200b}';
/// The actor of the web script: a character outside the BMP, then an `x`.
const ASTRAL: &str = "agent:\u{1F300}x";
const ASTRAL_NAME: &str = "\u{1F300}x";

fn hero_name() -> String {
    format!("He{RLO}ro x{ZWSP}")
}

fn title_name() -> String {
    format!("Ti{ZWSP}tle x{RLO}")
}

fn card_name() -> String {
    format!("Ca{RLO}rd x{ZWSP}")
}

/// What no screen may hold in a text, a label or a description, nor the accessibility tree in a name, a value or a state.
fn assert_clean(rt: &Rt) {
    assert_clean_shown(rt);
    let tree = rt.accessibility_json().to_string();
    for needle in ["\\u202e", "\\u200b", "\\u202E", "\\u200B"] {
        assert!(
            !tree.contains(needle),
            "the accessibility tree holds {needle}"
        );
    }
}

/// The same for what the screens draw, with the text field left out: it shows what the person typed, and the web script leaves its
/// textarea out of the markup it reads for the same reason.
fn assert_clean_shown(rt: &Rt) {
    for e in rt.elements() {
        if e.key.as_deref() == Some("input") {
            continue;
        }
        for s in [&e.text, &e.label, &e.description].into_iter().flatten() {
            assert_eq!(
                meldframe_text::first_hidden(s, true),
                None,
                "{s:?} of {:?} holds a hidden character",
                e.key
            );
        }
    }
}

/// The window with the Activity tab open and the agent's two batches in it: the first writes a frame, a text, a collection whose two
/// modes have hostile names and a colour; the second moves the frame and adds a rectangle with a hostile name.
fn scene() -> (Rt, Server) {
    let (mut rt, mut server) = started();
    let hero = json!({"id": "hero", "type": "frame", "name": hero_name(), "parentId": null, "x": 0, "y": 0, "w": 480, "h": 260, "fill": "#1d3b6e"});
    let title = json!({"id": "title", "type": "text", "name": title_name(), "parentId": "hero", "x": 32, "y": 32, "w": 300, "h": 40,
        "text": "Hello", "fontSize": 24, "fill": "#ffffff"});
    let collection = json!({"type": "addCollection", "collection": {"id": "hc", "name": "appearance-x", "modes": [
        {"id": "ml", "name": format!("Li{ZWSP}ght{RLO}")}, {"id": "md", "name": format!("Da{RLO}rk {ZWSP}")}]}});
    let variable = json!({"type": "addVariable", "variable": {"id": "hbg", "collection": "hc", "name": "color/bg", "type": "color",
        "values": {"ml": "#ffffff", "md": "#111111"}}});
    server.batch(
        &mut rt,
        1,
        ASTRAL,
        "a",
        Some("Hostile names."),
        vec![add(hero), add(title), collection, variable],
    );
    let card = json!({"id": "card", "type": "rect", "name": card_name(), "parentId": "hero", "x": 20, "y": 120, "w": 100, "h": 60, "fill": "#ffffff"});
    server.batch(
        &mut rt,
        2,
        ASTRAL,
        "b",
        None,
        vec![update("hero", json!({"x": 40})), add(card)],
    );
    (rt, server)
}

#[test]
fn a_hostile_node_name_is_drawn_clean_in_the_row_the_label_the_properties_and_the_batch_summary() {
    let (mut rt, _server) = scene();
    assert_eq!(words(&rt, "name-hero").as_deref(), Some("Hero x"));
    assert_eq!(words(&rt, "name-title").as_deref(), Some("Title x"));
    assert_eq!(must(&rt, "pick-hero").label.as_deref(), Some("Hero x"));
    assert_clean(&rt);
    // The Activity tab is open: the summary of the second batch names the node it added, as the app layer words it.
    let summary = words(&rt, &bk("summary", ASTRAL, "b")).expect("the summary");
    assert!(
        summary.starts_with("1 added, 1 changed:") && summary.contains("Card x"),
        "{summary:?}"
    );
    // The Properties panel starts the name field from the name as it is shown.
    click(&mut rt, "tab-design");
    click(&mut rt, "pick-hero");
    assert_eq!(shown(&rt, "prop-name"), "Hero x");
    assert_clean(&rt);
}

#[test]
fn the_actor_is_the_clean_name_of_the_agent_and_the_row_the_lane_and_the_ring_wear_one_tone() {
    let (rt, _server) = scene();
    assert_eq!(
        words(&rt, "actor-name-hero").as_deref(),
        Some(ASTRAL_NAME),
        "the row names the agent"
    );
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains(&format!("Last changed by {ASTRAL_NAME}")),
        "and says so to the accessibility tree"
    );
    assert_eq!(
        words(&rt, &lk("lane-name", ASTRAL)).as_deref(),
        Some(ASTRAL_NAME),
        "the lane is named by the clean name"
    );
    // The same colour on the screen: the dot of the row and the dot of the lane have one fill.
    let row = must(&rt, "actor-dot").fill.hex();
    let lane = must(&rt, &lk("lane-dot", ASTRAL)).fill.hex();
    assert_eq!(row, lane, "one actor, one colour");
    // The ring is the app layer's: it holds the same view as the lane, with the clean name. The canvas draws none (`parity_activity.rs`
    // pins that), so the colour of the ring is the tone the app layer gives it, which is the lane's, and no pixel.
    let state = rt.state.app().state();
    let ring = state
        .activity
        .touches
        .iter()
        .find(|t| t.actor == ASTRAL)
        .expect("a ring for the working agent");
    assert_eq!(ring.view.name, ASTRAL_NAME);
    let lane_view = state
        .activity
        .lanes
        .iter()
        .find(|l| l.view.actor == ASTRAL)
        .expect("the lane");
    assert_eq!(ring.view, lane_view.view, "the ring and the lane agree");
    assert_clean(&rt);
}

#[test]
fn a_hostile_mode_name_is_clean_in_the_variables_panel_the_value_field_and_the_manage_view() {
    let (mut rt, _server) = scene();
    click(&mut rt, "tab-design");
    assert_eq!(must(&rt, "modes-ml").label.as_deref(), Some("Light"));
    assert_eq!(must(&rt, "modes-md").label.as_deref(), Some("Dark"));
    assert_eq!(
        input(&rt, &keys::value("hbg", "ml")).label.as_deref(),
        Some("color/bg in Light"),
        "the field is named by the clean mode"
    );
    assert_clean(&rt);
    click(&mut rt, "var-manage");
    assert!(rt.state.app().state().manage.open);
    let all: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(
        all.iter().any(|t| t == "Light") && all.iter().any(|t| t == "Dark"),
        "the manage view lists both modes by their clean names: {all:?}"
    );
    assert_clean(&rt);
}

/// The web script reads the exported text in its dialog: the slug of a mode has no hidden character and the collection's name is the
/// one the core accepted. No Rune view draws the Export variables dialog (`parity_io.rs` pins the button as off), so the text is read
/// from the app layer's state, which is what the dialog will draw, and the test also asserts that no element shows it: when a view does,
/// this fails and the row's answer moves to the dialog.
#[test]
fn the_exported_text_is_clean_and_no_view_draws_it() {
    let (mut rt, _server) = scene();
    act(&mut rt, vec![Action::OpenVariablesExport {}]);
    let state = rt.state.app().state();
    let css = &state
        .variables_io
        .export
        .as_ref()
        .expect("the export is built")
        .css;
    assert_eq!(meldframe_text::first_hidden(css, true), None, "{css:?}");
    assert!(css.contains("--appearance-x-color-bg: #ffffff;"), "{css}");
    assert!(
        css.contains(":root[data-mode-appearance-x=\"da-rk\"] {"),
        "{css}"
    );
    let drawn = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.text)
        .any(|t| t.contains("--appearance-x"));
    assert!(
        !drawn,
        "a view draws the exported text now: ask it in the dialog"
    );
}

/// Names in rules that are not the root: nothing is imported, the file is not changed, and the report names what was skipped.
#[test]
fn the_report_of_an_import_names_what_was_left_out_and_holds_no_hidden_character() {
    let (mut rt, _server) = scene();
    click(&mut rt, "tab-design");
    click(&mut rt, "var-import");
    let before = rt.state.app().vars().variables.len();
    enter(
        &mut rt,
        "import-text",
        &format!(".card{RLO} {{ --local{ZWSP}: #ffffff; }}\n.x {{ --other{RLO}: 1; }}"),
    );
    click(&mut rt, "import-run");
    let result = serde_json::to_value(
        rt.state
            .app()
            .state()
            .variables_io
            .import
            .as_ref()
            .expect("a result"),
    )
    .expect("data");
    assert_eq!(result["status"], "nothing", "{result}");
    assert_eq!(
        rt.state.app().vars().variables.len(),
        before,
        "the file is not changed"
    );
    let rows: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("import-entry@"))
        })
        .flat_map(|e| e.text)
        .collect();
    let seen = all_texts(&rt);
    assert!(
        seen.iter().any(|t| t.contains(".card")) && seen.iter().any(|t| t.contains(".x")),
        "the report names both rules: {rows:?} {seen:?}"
    );
    assert_clean_shown(&rt);
}

fn all_texts(rt: &Rt) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text).collect()
}

/// The web script chooses files with hostile names and reads the note. The shell reads no file (`parity_io.rs` pins that), so the
/// note is never on screen; what is asked here is what the app layer keeps as the name, which is what a note would be made from.
#[test]
fn the_name_of_a_chosen_file_is_made_safe_and_cut_by_the_app_layer_and_no_note_is_drawn() {
    let (mut rt, _server) = scene();
    click(&mut rt, "tab-design");
    click(&mut rt, "var-import");
    let source = |rt: &Rt| rt.state.app().state().variables_io.import_source.clone();
    for (name, want) in [
        (format!("th{RLO}eme{ZWSP}.css"), "theme.css".to_owned()),
        (format!("{RLO}{ZWSP}"), String::new()),
        (format!("{}.css", "a".repeat(300)), "a".repeat(128)),
    ] {
        act(&mut rt, vec![Action::ChooseVariablesImportSource { name }]);
        assert_eq!(source(&rt).as_deref(), Some(want.as_str()));
    }
    assert!(
        element(&rt, "import-note").is_some_and(|n| n.text.is_none())
            && !all_texts(&rt).iter().any(|t| t.starts_with("Read ")),
        "the gap closed: a note about a file is drawn, ask it as the web script does"
    );
    assert_clean(&rt);
}

/// A server that answers every request with a status and a body of the test's own, on the loopback address.
fn stand(status: u16, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let url = format!("http://{}", listener.local_addr().expect("an address"));
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut seen = Vec::new();
            let mut buf = [0u8; 1024];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => seen.extend_from_slice(&buf[..n]),
                }
            }
            let reply = format!(
                "HTTP/1.1 {status} Stand\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    url
}

/// The web script has the server answer 500 with a body that holds the two hidden characters and a bell, and reads "The server
/// answered 500: bad body!" on the error page. The native network half never keeps a body (`Problem` holds a status), so the page has
/// the status and nothing the server said; the same assertion on the whole page (every text, label and description, and the tree)
/// holds that nothing hidden reaches it either way. The words differ from the web page's by design (no body, no colon).
#[test]
fn the_error_page_never_shows_what_the_server_said_and_holds_no_hidden_character() {
    use feedback_ui_rune::keys as fk;
    use meldframe_desktop::State;
    use meldframe_desktop::WINDOW_SIZE;
    use meldframe_desktop::editor::{Root, spec};
    use meldframe_net::Config;
    use rune::Env;
    let url = stand(500, "bad\u{202e}\u{200b} body\u{7}!");
    let config = Config::new(&url, "file_dev", "user:desktop", &"t".repeat(32)).expect("a config");
    rune::text::set_system_fonts(false);
    let mut rt = rune::App::new(spec(Root::Editor, State::offline))
        .init(move || State::connect(config))
        .headless_runtime(WINDOW_SIZE, Env::new(true, 1.0));
    let start = std::time::Instant::now();
    let mut t = 0.0;
    while element(&rt, fk::ERROR_PAGE).is_none() {
        t += 0.02;
        rt.frame(t);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "timed out waiting for the error page"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let detail = text_under_key(&rt, "detail-text").expect("the page's detail");
    assert!(detail.contains("answered 500"), "{detail:?}");
    assert!(
        !detail.contains("bad") && !detail.contains("body"),
        "the page shows the status and none of what the server said: {detail:?}"
    );
    assert_clean(&rt);
}

fn text_under_key(rt: &Rt, key: &str) -> Option<String> {
    element(rt, key).and_then(|e| e.text)
}

/// The keyboard reaches the hostile row as it reaches any other: Tab to its button and Space selects it, and the Properties name
/// field then starts from the clean name (the same path a person with a keyboard takes).
#[test]
fn the_keyboard_reaches_a_hostile_row_and_selects_it() {
    let (mut rt, _server) = scene();
    click(&mut rt, "tab-design");
    common::parity::tab_to(&mut rt, "pick-hero");
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.app().state().selection, ["hero"]);
    assert_eq!(shown(&rt, "prop-name"), "Hero x");
}
