//! The command keys of the shell: a key the window hears, sent to the app layer as `Action::Key`.
//!
//! Rune hands a window the keys that no focused control took (`AppSpec::on_key`). The shell turns each one into what the app layer
//! reads (`KeyInput`: the key as the platform names it, the physical code where Rune has it, the modifiers, whether it repeats, and
//! where the focus is), and the app layer decides what it means (E8.1.1: the tools, undo and redo, the arrows, Escape, the panel keys,
//! `?` and Control or Command and K). The shell holds no key table of its own. A key that Rune has no name for here (a function key, a
//! media key) is not sent.
//!
//! Command and Control: Rune reports the primary modifier of the platform as `cmd` (Command on a Mac, Control elsewhere, with `ctrl`
//! set beside it). The app layer takes either as the command key, so on a Mac `cmd` is sent as `meta` and elsewhere as `ctrl`, and the
//! sheet and the palette write the key for the platform (`State::mac`).

use crate::State;
use editor_layout_rune::CARD_KEYS;
use meldframe_app::keys::{Makes, decide};
use meldframe_app::{Action, Event, KeyFocus, KeyInput, Modifiers, Overlay};
use meldframe_ui_rune::controls::Menu;
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode, Tx};

/// The name the platform gives a key (`KeyboardEvent.key`), for the keys the app layer can answer; none for the others.
fn name(key: &Key) -> Option<String> {
    Some(match key {
        Key::Text(text) => text.clone(),
        Key::Command(c) => c.to_string(),
        Key::Enter => "Enter".into(),
        Key::Escape => "Escape".into(),
        Key::Delete => "Delete".into(),
        Key::Backspace => "Backspace".into(),
        Key::Up => "ArrowUp".into(),
        Key::Down => "ArrowDown".into(),
        Key::Left => "ArrowLeft".into(),
        Key::Right => "ArrowRight".into(),
        _ => return None,
    })
}

/// The modifiers the app layer reads: Command on a Mac is `meta`, the primary modifier elsewhere is `ctrl`.
pub fn modifiers(mods: Mods, mac: bool) -> Modifiers {
    Modifiers {
        ctrl: mods.ctrl || (mods.cmd && !mac),
        meta: mods.logo || (mods.cmd && mac),
        alt: mods.alt,
        shift: mods.shift,
    }
}

/// The key input for a key event, or none for a key the shell does not send. `physical` is where the key sits (`Digit1`: Option
/// changes the character on a Mac, so the panel keys are matched by it).
pub fn input(
    event: &KeyEvent,
    physical: Option<PhysicalKeyCode>,
    repeat: bool,
    mac: bool,
    focus: KeyFocus,
) -> Option<KeyInput> {
    Some(KeyInput {
        key: name(&event.key)?,
        code: physical.map(|code| format!("{code:?}")).unwrap_or_default(),
        modifiers: modifiers(event.mods, mac),
        repeat,
        // A key of an input method that is composing belongs to the field that has the composition, which takes it before the window
        // hears it; the window is never told one.
        composing: false,
        focus,
    })
}

/// The menus of the editor: the web page does not send Control or Command and K while one is open (its menu keeps the key), and the
/// app layer cannot know a menu, whose open state is the component library's. A menu has its key here, and the focus is inside its
/// surface while it is open. A new menu is added here; `tests/menu_keys.rs` counts the menus the feature crates build and fails for one that is not listed.
pub const MENUS: [&str; 1] = [properties_ui_rune::WEIGHT_MENU];

/// Whether the focus is in a menu that is open.
fn menu_open(tx: &Tx) -> bool {
    MENUS
        .iter()
        .any(|key| tx.focus_within(&Menu::surface_key(key)))
}

/// Where the focus is, for the app layer's rule that what the focus owns is not an editor key: nothing focused is the page, a field
/// of the shell owns every key, a control or a card of an open overlay owns the plain ones, and so does a control inside one of the
/// four cards (the web layout marks them `data-owns-keys`: Delete or a tool letter typed on a button or a row of a card is not the
/// canvas's). Any other control, the tool bar and the status strip among them, owns Enter only. A combination with Control, Command or
/// Option is the editor's wherever the focus is, which is the app layer's rule and not decided here.
fn focus(state: &State, tx: &Tx) -> KeyFocus {
    match tx.focused() {
        None => KeyFocus::Page,
        Some(key) if state.is_field(key) => KeyFocus::TextField,
        Some(_) if state.app().state().overlay.is_some() => KeyFocus::Region,
        Some(_) if CARD_KEYS.iter().any(|card| tx.focus_within(card)) => KeyFocus::Region,
        Some(_) => KeyFocus::Control,
    }
}

/// The window's `on_key`: true when the app layer answered the key, which consumes it.
///
/// Answered is `Event::KeyHandled`, the app layer's own word for "the key was the editor's", and not "some event was raised": a
/// key can make an action that raises another event and moves nothing (an arrow that the file refuses raises `Event::Refused`), and
/// that key is left to whatever else answers it. `the_window_consumes_a_key_only_when_the_app_layer_marked_it_as_the_editors`
/// (`tests/keys.rs`, which calls this function) holds that.
///
/// The key that opens the palette is not sent while a menu is open, and is consumed all the same, as the web page does (it calls
/// `preventDefault` and dispatches nothing): the menu keeps the key.
///
/// Space is the shell's: the pointer machine of the app layer pans while `PointerInput::space` is held, and it reads the flag off
/// each pointer event, so the shell tracks the key here (a press sets the flag the pointer actions stamp through
/// [`State::set_space`], and the key is consumed without reaching the app layer — the app layer's table has no row for a bare
/// Space, and a held Space would repeat into it), and [`on_key_up`] clears the flag.
pub fn on_key(state: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if is_space(event) {
        state.set_space(true);
        return true;
    }
    let focus = focus(state, tx);
    let Some(input) = input(
        event,
        tx.physical_key(),
        tx.key_repeat(),
        state.mac(),
        focus,
    ) else {
        return false;
    };
    if opens_palette(&input) && menu_open(tx) {
        return true;
    }
    state.apply_key(input)
}

/// The window's key releases: the shell's Space goes, and the app layer answers nothing (it reads the releases it needs off the
/// pointer events' `space` flag). True only when the key was the shell's. The `Tx` is unused today; the handler keeps it because
/// a root's `on_key_up` takes one.
pub fn on_key_up(state: &mut State, event: &KeyEvent, _tx: &mut Tx) -> bool {
    if is_space(event) {
        state.set_space(false);
        return true;
    }
    false
}

/// Whether this event is Space, whatever the platform names it (`Key::Text(" ")`, and a browser's `code: "Space"` has the same
/// logical key). A composition never produces a bare space, so the field is not in the way.
fn is_space(event: &KeyEvent) -> bool {
    event.key == Key::Text(" ".into())
}

/// Whether the app layer reads this key as the one that opens or closes the palette (its own table says which key that is).
fn opens_palette(input: &KeyInput) -> bool {
    decide(input) == Some(Makes::ToggleOverlay(Overlay::Palette))
}

impl State {
    /// Send a key to the app layer and say whether it answered: `Event::KeyHandled` was raised for it.
    pub(crate) fn apply_key(&mut self, input: KeyInput) -> bool {
        let before = self.app().state().overlay;
        let effects = self.app.dispatch(Action::Key { input });
        self.settle(effects, before)
            .iter()
            .any(|e| matches!(e, Event::KeyHandled {}))
    }
}
