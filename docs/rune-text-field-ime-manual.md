# Rune text field: input method manual script (E8.3.8, C7)

Status, 2 Dec 2026: written, **not run by anyone**. It needs a Mac, the real input sources and a person: an input method's candidate window
is drawn by the system, and whether marked text and a candidate window sit at the caret is something only a person can see. Every cell of
every table below is empty on purpose, and nothing in this file is a result. It was written on a Linux machine from the source of this
repository and of Rune at the pinned revision, not on a Mac: a step, a key or a menu name that does not match the Mac in front of you is
a mistake of this file to be corrected, not a failure of the build. The commands (`curl`, `snap`) follow the shape of
`packages/web-e2e/scripts/text-edit-e2e.mjs` and of `crates/integrations/meldframe-http/src/snapshot.rs`; they were not run against a server while
this was written.

This is the script for the field that E8.3.8 builds (`frontends/rune/crates/features/text-edit-ui-rune`, mounted by the desktop shell,
`meldframe_desktop::canvas`). It is the C7 criterion of `docs/spikes/rune-desktop-spike.md` section 10, with the five input sources and
the four checks (K1 to K4) unchanged. `docs/rune-web-a11y-ime-manual.md` Part B is the same criterion for the web page, written before the field
existed; this file replaces its precondition (the page now has a field) and keeps its table. `meldframe-measure c7` is still a stub that
prints `skipped`: it creates no file and counts nothing, so the counting below is done by hand.

## What the field does (what you should expect)

- **Open.** Two quick clicks on a text node, or Return with the text node selected (the key table of the app layer, E8.3.10). The field
  is laid over the node, at its place and size, with the text all selected and the caret in it.
- **While typing or composing.** The draft, the caret and the marked text stay in the field. Nothing is sent to the server for a keystroke
  or for marked text.
- **Commit.** Command and Return, or clicking outside the field, sends the text once: one change to the file, one undo step. A plain
  Return is a line break. An unchanged text sends nothing.
- **Escape.** Closes the field and keeps the draft out of the file. While text is marked, Return and Escape belong to the input method.
- **Deleted by someone else.** The field closes and nothing is sent for the draft. The app layer raises the notice "That node no longer
  exists", but the desktop shell does not show events yet, so you will not see it: record that, do not fail the check for it (the notice
  is held by the app layer's tests, `crates/app/meldframe-app/tests/text_edit.rs`).

## Before you start

1. A Mac. Record its model and chip, the macOS version, and the input sources and keyboard layout names exactly as macOS shows them
   (System Settings, Keyboard, Text Input, Input Sources). Add the five sources of the table.
2. A checkout of this repository on the commit you record, with the toolchain of `frontends/rune` (`rust-toolchain.toml`; run cargo from
   inside that directory and pass `--locked`).
3. A development server with two credentials of different actors. `docs/epics.md` (E5.1) and `AGENTS.md` ("Two tokens for a run with an
   agent") say how: put the editor's token (the one in `.dev-token`, actor `agent:dev`) and a second token of 16 bytes or more with another
   actor, for example `agent:claude`, in `MELDFRAME_DEV_TOKENS` of `.env` as `token:workspace:actor` entries, and start `just dev-server`.
   Call them `$TOKEN` (the editor's) and `$OTHER` (the second).
4. A new file with a frame and a text node. Use a new file name for each run (the server keeps files), and send these two changes with
   either token (`$S` is the server, `http://127.0.0.1:8080` by default; the shape is the one of `packages/web-e2e/scripts/text-edit-e2e.mjs`):

   ```sh
   S=http://127.0.0.1:8080; F=ime-$(date +%s)
   post() { curl -s -X POST "$S/v1/files/$F/tools/apply_commands" -H "authorization: Bearer $TOKEN" \
     -H 'content-type: application/json' -d "{\"ops\":[{\"key\":\"$1\",\"command\":$2,\"deps\":[]}]}"; }
   post k1 '{"type":"addNode","node":{"id":"F1","name":"Frame","type":"frame","parentId":null,"x":0,"y":0,"w":600,"h":400,"fill":"#ffffff"}}'
   post k2 '{"type":"addNode","node":{"id":"T1","name":"Title","type":"text","parentId":"F1","x":40,"y":60,"w":300,"h":40,"text":"Hello","fontSize":24}}'
   ```
5. Open the desktop app on that file, from `frontends/rune`: `MELDFRAME_FILE=$F cargo run --release --locked -p meldframe-desktop`
   (the address, the actor and the token come from the environment and `.dev-token`, never from an argument). The window shows the bar
   (Move, Undo and the status line) over the canvas; wait for the status to say Connected. The frame is at the canvas's top left, and the
   text is at 40, 60 inside it.
6. A way to read what the server holds, used before and after every step:

   ```sh
   snap() { curl -s -H "authorization: Bearer $TOKEN" "$S/v1/files/$F" | python3 -c \
     'import json,sys; d=json.load(sys.stdin); print("seq", d["seq"], "text", [n["text"] for n in d["nodes"] if n["id"]=="T1"])'; }
   ```

   `seq` is the number of changes the file has had. Write down `seq` and the text of `T1` as the "op count" of each step.
7. The undo depth is read with the bar's Undo button: it is dimmed when there is nothing to undo. Pressing it sends an undo as a change
   of its own, so it raises `seq`: read the depth last, or use a new file for each source.

## The five input sources, each on its own

1. Japanese, Kana: type romaji or kana, convert to kanji with the space bar, choose a candidate, Return.
2. Chinese, Simplified, Pinyin: choose a candidate with a number key, and again with the arrow keys.
3. Korean, 2-Set: compose a syllable with jamo.
4. The Emoji and Symbols picker (Control, Command, Space): insert an emoji at the caret.
5. Dead keys (U.S. International PC: an accent key then a letter; and Option-e then a vowel), a dead key then a space, and a dead key then
   a key that cannot take the accent.

## The four checks, for each source

Start each source on a new file (or put `T1` back to `Hello`) and write down `seq` first.

- **K1, inline.** Double click the text. The field opens over it with `Hello` selected. Switch to the input source and type to start a
  composition. Look: the marked text is in the field at the caret with the input method's underline, and the candidate window sits at the
  caret (a candidate window anywhere else is a fail). Run `snap`: `seq` has not moved.
- **K2, one commit, one undo.** Finish the composition (Return for the kana and pinyin conversions, a number key or the arrows for a
  candidate; Return here is the input method's) and look: the text is in the field, no line break was added, and the field is still open.
  Run `snap`: `seq` has not moved. Press Command and Return: the field closes. `snap` shows `seq` one higher and the whole new text. Press
  Undo once: the text is the one from before the edit (`snap`: the old text, and `seq` one higher again, because an undo is a change).
- **K3, Escape.** Open the field, start a composition and press Escape while text is marked: the input method cancels its marked text,
  the field stays open and keeps the text from before. Press Escape again: the field closes. `snap`: `seq` and the text are those from
  the start of the check, and the draft is nowhere in the file.
- **K4, deleted by someone else.** Open the field and leave marked text on screen. From a second terminal, with `$OTHER`, delete the node:
  `curl -s -X POST "$S/v1/files/$F/tools/apply_commands" -H "authorization: Bearer $OTHER" -H 'content-type: application/json' -d '{"ops":[{"key":"d1","command":{"type":"removeNode","id":"T1"},"deps":[]}]}'`.
  Look: the field closes, and the candidate window is gone. `snap` shows `seq` one higher (the other actor's change) and no `T1`: nothing
  was written for your draft. Press a few keys with the input source still on: they must not start a composition anywhere (the
  input method is not left in composition). The notice cannot be judged on this build (see above): write "not shown".

**Pass:** all four checks hold for all five sources. One failed check on one source is a failure of C7 (tripwire T1 of ADR-0027); the
owner decides what follows. A failure names the source and the check, and says whether the fault looks to be in Rune's input method support
(winit and its patch), in the app layer's text edit rule, or in this field.

## What the automated tests already hold, so you do not need to look for it

In the headless Rune runtime, with the real app layer: marked text is in the field and never in the draft; no action and no change for
marked text; Return, Command and Return and Escape that arrive while text is marked commit and cancel nothing; the converted text is one
change and one undo step; Escape with nothing marked sends no change; a node deleted while text is marked closes the field and sends
nothing; leaving the field with text marked commits the marked text once (Rune finishes the composition first). They send `Ime` events
to the runtime; they do not use an input method. A real one may send the events in another order or consume keys differently, which is
what this script is for.

## Run record

| Field | Value |
|---|---|
| Date and person | |
| Commit of this repository | |
| Mac (model, chip), macOS version | |
| Server (commit, how started), the actors of the two tokens | |
| Window or page (desktop window; or the web page and the browser with its full version) | |

## Results

One row for each input source. A cell is `pass`, `fail` or `not run`, with the observation in the notes: the name of the input source as
macOS shows it, `seq` before and after each step, and the undo depth. Keep any recording outside the repository, with its SHA-256.

| Input source | K1 inline | K2 one commit, one undo | K3 Escape | K4 deleted by someone else | Notes |
|---|---|---|---|---|---|
| Japanese, Kana | | | | | |
| Chinese, Simplified, Pinyin | | | | | |
| Korean, 2-Set | | | | | |
| Emoji and Symbols picker | | | | | |
| Dead keys (U.S. International PC, Option-e) | | | | | |

## Not covered

Windows and Linux input methods (E8.5 asks each platform for its own), the web page in Safari and Chromium (Part B of
`docs/rune-web-a11y-ime-manual.md` has that table; build the page with a scene that has a text node, `apps/web-rune/build.sh --scene FILE`,
because the default scene has none), a screen reader, and the notice of a deleted node on screen.
