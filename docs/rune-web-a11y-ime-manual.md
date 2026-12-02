# Rune web: VoiceOver and input method manual script (E8.4.5)

Status, 30 Nov 2026: written, **not run by anyone**. It needs a Mac and a person: VoiceOver is spoken output that only a person
can judge, and an input method's candidate window is drawn by the system, not by the page. The automated part is
`frontends/rune/apps/web-rune/scripts/a11y.mjs` (`just web-rune-a11y`): it ran on Linux Chromium only and says what it covers.
Nothing here, the gestures, the menu names and the settings included, was tried on a Mac: it was written on a Linux machine from
the page the app publishes and from knowledge of macOS and Safari, and a step that does not match the Mac in front of you is a
mistake of this file to be corrected, not a failure of the build. Part A (VoiceOver) can be run today on what the app has. Part B (input methods) cannot be run today: the Rune web build has no
text field to give the focus to, so there is no composition to watch. Part B is the script that is ready for the day E8.3.8
adds the field. Nothing in this file is a result: every cell of every table below is empty on purpose.

Sources: E8.4.5 and E8.3.8 of `docs/epics.md`, C7 and C8 of `docs/spikes/rune-desktop-spike.md` (sections 10 and 11),
and the source of Rune at the pinned revision (`crates/rune/src/platform/web/bridge.js`, `crates/rune/src/runtime/web/a11y.rs`).

## What the page is, for a screen reader

Rune draws into a canvas, which a screen reader cannot read. Beside the canvas it keeps a hidden accessibility mirror of the
interface in the page (`[data-rune-a11y]`): native elements (`button`, `p`) and groups, positioned over what is drawn, so that
assistive technology, the keyboard and Find in page meet something. Nothing in this repository documents the claim that Rune's
accessibility on the web is a DOM mirror of native tags, beyond the two things below: what the source of Rune says of its mirror,
and what `a11y.mjs` saw on this build, in Chromium on Linux: a `div role="document"` holding `button` Move, `button` Undo, a `p` with the status words and a
`div role="group"` named Canvas; the canvas element itself becomes `role="application"` named Meldframe (Rune takes the name from the page title) once it has the focus,
and Rune keeps the keyboard focus inside it, named by `aria-activedescendant` (a focus proxy, `role="button"`, the label of the
control). The module note of Rune's `runtime/web/a11y.rs` describes the mirror: "landmarks, headings, text runs with inline links, links, images and
buttons positioned over the canvas" (`runtime/web/a11y.rs`, module note).

Two hidden fields are created with the page, whether or not any view has a field: a `textarea` (`aria-label="Text input"`) and an
`input type=password`. Rune sends the browser's keystrokes and composition events through them to the canvas's text editing. In the
running page today both are inert, one pixel, transparent and not in the tab order (asserted by `a11y.mjs`).

## Before you start (both parts)

1. A Mac. Record its model and chip, the macOS version and the language settings, in the run record below.
2. Safari (the current release) and Chromium (Chrome or a Chromium build), with their full versions: Safari menu, About Safari.
3. The build, from a checkout of this repository on the commit you record:
   `bash frontends/rune/apps/web-rune/build.sh` (it needs the toolchain of `frontends/rune`, Python 3.11 or newer and the
   wasm-bindgen CLI of the Rune lock, see `AGENTS.md`), then `node frontends/rune/apps/web-rune/scripts/serve.mjs` and open
   `http://127.0.0.1:8090/`. Or build on another machine, copy the `.web` folder to the Mac and run
   `node frontends/rune/apps/web-rune/scripts/serve.mjs --dir <the folder>` (it needs only Node). The page reads a scene file served
   beside it and has no server connection yet (E8.4.2): the status line says so.
4. Wait for the first frame: the bar with Move and Undo and the status line. Click the box in the canvas (the box at about
   110, 110 in the scene file): it is selected, and Move is no longer dimmed.

## Part A: VoiceOver on Safari (runnable today)

Set-up. Turn VoiceOver on with Command+F5 (or by pressing Touch ID three times). The VoiceOver keys, written VO, are Control and
Option together. In Safari's settings, Advanced, tick "Press Tab to highlight each item on a webpage": without it Tab skips buttons and links
in Safari, and in Safari Option+Tab does the opposite of whatever that preference is set to. Full Keyboard
Access is a separate system setting (System Settings, Keyboard) that this script does not use; record whether either is on. Open the page. Keep the VoiceOver caption panel on
(VoiceOver Utility, Visuals, Show caption panel) and copy the text it shows into the table: what VoiceOver says is the result.

Gestures: VO+Right and VO+Left move through the page in order; VO+Space presses the item; VO+Shift+Down enters an item (a group or
an application) and VO+Shift+Up leaves it; VO+U opens the rotor (headings, links, buttons, landmarks); VO+A starts reading from the
current position (not verified on a Mac); Tab and Shift+Tab move to the next and the previous control. Safari's Web Inspector (Develop menu, Show Web Inspector,
Elements, a node, Accessibility) shows the role and the name of a node, which settles a doubt about what the page publishes.

| # | Do | Must be announced (the criterion) | What VoiceOver said | Pass or fail | Notes |
|---|---|---|---|---|---|
| A1 | Load the page, nothing selected, then VO+A (reading from where VoiceOver is; start at the top of the page) | The page is named Meldframe; Move and Undo as buttons and dimmed (unavailable); the status words "Connecting: this build has no server connection"; a group named Canvas | | | |
| A2 | VO+Right to Move | "Move", button, dimmed | | | |
| A3 | Select the box with the pointer, VO+Right to Move | "Move", button, and not dimmed; Undo still dimmed | | | |
| A4 | Tab | The focus lands on Move (the only enabled control; a dimmed button is skipped). Name and role announced; a focus ring is seen around Move | | | |
| A5 | VO+Space on Move | The box moves; Undo is announced as available the next time it is reached | | | |
| A6 | Tab to Undo, VO+Space | The box goes back; Undo is dimmed again | | | |
| A7 | VO+Right to the status | The status words are read as text. Record whether a change of the status is announced when it changes (it is a paragraph, not a live region today: observed, not a criterion) | | | |
| A8 | VO+Right to the canvas, VO+Shift+Down | The group is named Canvas; the canvas, once focused, is an application named Meldframe. Record what is read when entering it | | | |
| A9 | VO+U, the Buttons list | Move and Undo are listed by name | | | |
| A10 | Enter on the focused Move | Known gap (a11y.mjs): Enter does not press a focused button here, Space does. Record what happens, whether VoiceOver says anything | | | |
| A11 | The node list: VO+Right through the Layers panel | **Not present.** The criterion of C8 is that VoiceOver reads the Layers panel: each row by the node's name, and the selected row as selected. Fill in when E8.3.3 adds it | | | |
| A12 | The panels (Properties, Variables, Activity, Export) | **Not present.** Each panel by name and role; its controls by label; the Option+1 and Option+2 keys fold the panels and the state is announced. Fill in as E8.3.4 to E8.3.7 add them | | | |
| A13 | A toolbar as such | **Not present.** The buttons stand in the document today, not in a toolbar role; record how VoiceOver groups them | | | |

Pass for A1 to A10: every "must be announced" held. A fail of one is a finding, written with the exact words VoiceOver said. A11 to A13 are
the rest of the box in E8.4.5 and stay open until the panels exist.

## Part B: input methods on Chromium and Safari (not runnable today)

**Update, 2 Dec 2026.** The field now exists in the code (`frontends/rune/crates/features/text-edit-ui-rune`, mounted by the shell, E8.3.8): two quick
clicks on a text node, or Return on a selected one, open it, and the page links the same shell. The precondition below is how this part stood when it was
written. Part B can be run on a page built with a scene that has a text node (`apps/web-rune/build.sh --scene FILE`: the default scene has none); the steps in
the field's own terms, how to count the changes of the file and the desktop table are in `docs/rune-text-field-ime-manual.md`. This part has still been
run by nobody.

**Precondition, and why it is not met.** The text field of E8.3.8 does not exist: the desktop shell (and so the web build) has a bar
with Move and Undo, a status line and the canvas, and nothing else that takes a key. The hidden `textarea` has never been
given the focus in any run of `a11y.mjs`, and `a11y.mjs` shows no text box in Chromium's accessibility tree. A composition needs a
focused field, so there is nothing to compose into, and no standalone page is a stand-in: a toy page would test the browser, not
this path. Run Part B when the page has a field that the app layer edits (a rename of a node, or a text node, with begin, commit and
cancel as the app layer's `state.textEdit`). The languages and the four checks are the ones of C7 (`docs/spikes/rune-desktop-spike.md`
section 10) and are not changed here.

**Input sources**, each run on its own, in each of Safari and Chromium (System Settings, Keyboard, Text Input, Input Sources, to add them):

1. Japanese, Kana, typing romaji or kana and converting to kanji with the space bar, choosing a candidate, Return.
2. Chinese, Simplified, Pinyin, choosing a candidate with a number key and with the arrow keys.
3. Korean, 2-Set, composing a syllable with jamo.
4. The Emoji and Symbols picker (Control, Command, Space) and an emoji inserted at the caret.
5. Dead keys (U.S. International PC: an accent key then a letter; and Option-e then a vowel), a dead key then a space, and a dead key
   then a key that cannot take the accent.

**Checks, for each source** (C7's K1 to K4):

- **K1, inline.** While composing, the marked text shows in the field at the caret with the input method's underline, and the candidate
  window sits at the caret (a mispositioned candidate window is a fail).
- **K2, one commit, one undo.** After the commit the file has exactly one new op for the whole text, and one undo (Command Z) restores
  the text from before the edit. No op is sent for the marked text, and none while it changes.
- **K3, Escape.** Escape while marked text is shown lets the input method cancel it (the field keeps the text from before it); Escape
  again with nothing marked closes the field, and the file has no new op and the draft is not in the file.
- **K4, deleted by someone else.** With the field open and marked text on screen, a second credential with an actor of its own deletes
  the node. The field closes, the app layer shows the notice that the node is gone, no op is sent for the draft, and the input method is
  not left in composition. This needs a server connection, which the web build does not have until E8.4.2 lands.

What a person adds on the web, beyond C7:

- With the field focused, the browser's focus must be the hidden `textarea` (Web Inspector or DevTools, Elements: the focused element;
  `document.activeElement.getAttribute('aria-label')` is `Text input`). Leaving the field returns the focus to the canvas.
- To see the events a browser sends, paste this into the console before composing, and keep the output in the notes:
  `for (const t of ['compositionstart','compositionupdate','compositionend','beforeinput','input']) document.addEventListener(t, e => console.log(t, e.inputType ?? '', JSON.stringify(e.data), e.isComposing), true)`.
  Rune's bridge listens for the same events (`bridge.js`). The order and the `isComposing` values differ between browsers; the check is that K1 to K4 hold, not that the orders agree.
- Return that commits a composition must not also commit the field (one op, K2), and Escape that cancels a composition must not close the
  field (K3). Record each on both browsers.
- How the ops are counted is part of what the field's issue provides: `meldframe-measure c7` prints what it needs and does not run yet, and the
  web build has no connection to read a file's log from. Until then a person judges K2 by the Undo button and the text, and writes that.

**Automated plan, ready for the field.** When the field exists, add `scripts/ime.mjs` beside `a11y.mjs`, on Chromium, with the DevTools
protocol: focus the field by a click or a double click; assert `document.activeElement` is the `textarea` named Text input; send
`Input.imeSetComposition` (text, selectionStart, selectionEnd) and assert the marked text is in the element tree the app publishes and that
the app has queued no op; send `Input.insertText` with the converted text, commit, and assert one op and one undo step; start again and
send Escape, and assert the draft is not in the file; for K4, with a server, delete the node from a second credential and assert the field
closed. This checks the path from the browser's events to the app layer; it does not use a real input method, draws no candidate window
and does not run in WebKit (WebKit has no DevTools protocol; Playwright's `keyboard.insertText` could send a commit there, not a composition), so it never replaces the table below.

## Run record

| Field | Value |
|---|---|
| Date and person | |
| Commit of this repository, and the scene file | |
| Mac (model, chip), macOS version | |
| Safari version (full) | |
| Chromium or Chrome version (full) | |
| VoiceOver, and the settings changed from the default | |
| Server (none today) | |

## Results: input methods (Part B)

One row for each input source and browser. A cell is `pass`, `fail` or `not run`, with the observation in the notes (the op count and
the undo depth before and after each step, and the name of the input source as macOS shows it). Nothing has been run.

| OS | Browser and version | Input source | K1 inline | K2 one commit, one undo | K3 Escape | K4 deleted by someone else | Notes |
|---|---|---|---|---|---|---|---|
| | Safari | Japanese, Kana | | | | | |
| | Safari | Chinese, Simplified, Pinyin | | | | | |
| | Safari | Korean, 2-Set | | | | | |
| | Safari | Emoji and Symbols picker | | | | | |
| | Safari | Dead keys (U.S. International PC, Option-e) | | | | | |
| | Chromium | Japanese, Kana | | | | | |
| | Chromium | Chinese, Simplified, Pinyin | | | | | |
| | Chromium | Korean, 2-Set | | | | | |
| | Chromium | Emoji and Symbols picker | | | | | |
| | Chromium | Dead keys (U.S. International PC, Option-e) | | | | | |

## Not covered

Windows and Linux input methods and screen readers (E8.5 asks each platform for its own checks), iOS and iPadOS (mobile is off for now),
Firefox (it shows an unsupported page, E8.4.3), NVDA, JAWS and Orca, a screen reader other than VoiceOver, and the native desktop window,
whose accessibility is AccessKit and is C8 of the spike, not this file.
