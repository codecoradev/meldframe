# Rune parity checklist: desktop (E8.3.12) and web (E8.4.6)

Status, 2 Dec 2026, develop commit `b267643b`. Every browser script of the legacy web client has a row, with what it asserts, the
Rune tests that ask the same thing, a desktop status, the gap, and a web status. No row is `covered` for both targets, this file
ticks no box of `docs/epics.md`, and nobody has declared the Rune front end ready to replace the legacy clients: the owner does that.

Test names in this file were looked up in the sources at this commit (every `crate/file.rs::test` exists, checked with grep). No
test was run to write it: a name here says the test exists and what it asserts by its name and body, not that it passed.

Sources: E8.3.12, E8.4.6 and E8.6.2 of `docs/epics.md`, the status notes of E8.3.x and E8.4.x, ADR-0027,
`docs/web-retirement-plan.md`, the header comment of each script (`git ls-files 'packages/*/scripts/*'`), `AGENTS.md`.

## Purpose

The Rune front end is meant to replace the Svelte and React web clients (decision 45). The legacy clients are checked by browser
scripts, each of which asks a set of questions of a real browser. The gate is that every question has an answer for Rune, on the
native desktop (E8.3.12) and in the Rune web build (E8.4.6), or a written reason why it does not apply. This file is the list of
questions and the place where the answers are recorded. It runs nothing.

## How to read the tables

- **Script**: path under `packages/`. A dagger (†) marks the 13 scripts that box 1 of E8.3.12 names (editor, layout interaction,
  variables, manage view, import and export of variables, export, activity, checkpoints, image fill, border, shadow and
  ellipse): none of them can be not applicable. Border is two scripts and import and export of variables is one.
- **What it asserts**: one line, from the header of the script.
- **Rune test**: `crate/file.rs::test`, with `::test` repeating the file before it. Crates are under `frontends/rune/`:
  `desktop` is `apps/desktop`, `web-rune` is `apps/web-rune`, `snap` is `tools/snap`, `measure` is `tools/measure`, the rest are
  in `crates/features`, `crates/ui`, `crates/os` or `crates/core` under their own name. Web scripts are
  `frontends/rune/apps/web-rune/scripts/<name>.mjs`.
- **Desktop** and **Web**: a status, below. **Gap**: what the script asks and no Rune test asks, in one line.

Statuses:

- `covered`: every question of the script's header is asked by a named Rune test that exists at this commit.
- `partly`: some are; the gap column names the rest.
- `not covered`: no Rune test asks any of them.
- `n/a (proposed)`: the question has no meaning on the target; the reason is in the gap column. The owner accepts or rejects it,
  and until then it is counted apart and is not `covered`.

The web status needs the same questions answered through the Rune web build in Chromium and WebKit. WebKit has not been run on any
machine that wrote this file, so no web row can be `covered` today.

## What a Rune test here proves, and what it does not

- The desktop tests run on Rune's headless test host on Linux, on the real app layer (`meldframe-app`), with element tree goldens
  and the accessibility tree. No macOS window, no Metal, no real GPU, no screen reader and no real input method has run.
- The pixel tests (`pixels.rs` of the kit, the properties and the command crates, `rich_pixels.rs` of the canvas) need SwiftShader
  (`VK_ICD_FILENAMES`) and print SKIPPED in pull request CI. The tests that need the server (`desktop/net.rs`,
  `meldframe-net/live.rs`) print SKIPPED without `MELDFRAME_SERVER_BIN`.
- The desktop binary and the web build open the bar (Move, Undo and the canvas). The editor root (layout, Layers panel, the Variables
  section and Properties panel of the Design side, the manage view and Import variables dialog, canvas, palette, sheet, text field)
  is what `meldframe-snap` and the tests open; `apps/desktop/src/editor.rs` says that the desktop binary and the browser build still
  open the bar.
- No shell mounts the Activity or Export panels or dialogs, or the Export variables dialog: `apps/desktop` imports the canvas, command,
  layout, text edit, Layers, Properties, Variables and kit crates. The tests of those panels are at the crate seam, through the real
  app layer; the Properties and Variables panels are also driven through the editor root's window (`desktop/design_properties.rs`,
  `desktop/design_variables.rs`).
- No os adapter for a native file dialog or the clipboard exists (the tests use the null and memory adapters of `meldframe-io-core`),
  and `Effect::Raster` is not carried out by `meldframe-net` or `meldframe-net-web`, so no PNG is produced.
- The canvas draws no text, no guides and no touch rings (`canvas-ui-rune/src/lib.rs`, "What is not drawn"), and no host loads an
  image asset. The C3 oracle probes are not data (`meldframe-measure c3` is skipped).

## Who decides

The owner. E8.3.12 box 3 (the demo and the decision to continue to E8-E) and E8.4.6 (the owner declares the Rune web build at
parity or better than the React web client) are the owner's. Neither this file nor an agent declares either gate met. A row turns
`covered` in the pull request that adds the missing test, which says which questions of the script it covers, one by one.

## Rows: browser scripts

| Script | What it asserts | Rune test | Desktop | Gap | Web |
|---|---|---|---|---|---|
| web-chrome/overlays-e2e | Tooltip and Menu: delay and skip window, label and shortcut, Escape and leave, keyboard focus, arrows, a disabled row, Enter or click on a row, focus return, a row that opens a dialog, placement; the real shell on `/?layout` | `meldframe-ui-rune/tooltip.rs` (5 tests), `meldframe-ui-rune/overlays.rs::a_menu_opened_from_the_keyboard_has_the_focus_on_its_first_row_and_says_so`, `::the_arrows_move_over_the_rows_wrap_and_skip_the_disabled_row`, `::return_and_space_pick_the_focused_row_and_the_focus_goes_back_to_the_trigger`, `::a_click_on_a_row_picks_it_and_a_click_on_the_disabled_row_picks_nothing`, `::escape_and_a_press_outside_ask_for_the_close_and_the_focus_goes_back_to_the_trigger`, `meldframe-ui-rune/focus.rs::a_menu_row_that_opens_a_dialog_leaves_the_focus_to_the_dialog_which_gives_it_back_to_the_menu_trigger` | partly | No test asks the placement of a popup against its trigger; the shell's menus (File, New frame, zoom readout) do not exist in the editor root | not covered |
| web-chrome/states-e2e | Tab through `/?states` in both themes: focus ring (2 px, offset 2), 24 px hit area, a name on every icon-only button, disabled opacity, the drawn focus state equals the real one | `meldframe-ui-rune/controls.rs::every_state_of_every_control_is_a_golden_that_is_stable_across_two_runs`, `::every_control_in_every_state_has_a_name_a_role_and_a_hit_area_of_24_or_more`, `::the_accessibility_tree_names_each_control_by_role_and_says_when_it_is_disabled_or_on`, `meldframe-ui-rune/pixels.rs::the_focus_ring_of_every_control_is_the_ring_of_the_tokens_in_both_themes`, `::a_disabled_control_is_drawn_at_the_opacity_of_the_table_in_both_themes`, `meldframe-ui-rune/keyboard.rs::tab_focuses_a_button_with_the_ring` | partly | That a forced state of the gallery equals the live one is not asserted (the `focus` golden equals `default`); the ring and dimming are read in pixels only where SwiftShader is named | not covered |
| web-e2e/border-e2e † | Pixels of the canvas at the bands of an inside, a centred and an outside border on a rounded box and an ellipse, over a child, under a clip and under an opacity, and in a capture | `canvas-ui-rune/rich_cuts.rs::the_corner_the_shadow_and_the_border_of_a_child_are_cut_at_the_frame`, `canvas-ui-rune/rich_fade.rs::a_faded_box_is_faded_in_the_pixels_in_its_fill_shadow_image_and_border`, `canvas-ui-rune/rich_pixels.rs::shadows_are_behind_in_the_model_order_and_a_clip_does_not_cut_its_own_shadow` (a centred border over a clipped child), `::known_gap_the_border_of_a_plain_box_is_under_its_children_where_the_web_canvas_draws_it_over_them` | partly | No probe of the three border positions on a rounded box or an ellipse (an ellipse is a pill); no capture (nothing answers `Effect::Raster`); a border under the children of a plain box is a recorded known gap | not covered |
| web-e2e/canvas-e2e | Canvas harness: paints frame fill and background; a click selects; a drag reports world deltas and a final intent; Escape cancels; a handle drag is a resize intent; the wheel pans, Ctrl+wheel zooms around the cursor within limits; a two-pointer pinch zooms and moves no node; hover; follows the host's size; devicePixelRatio 2; paints without WebGL; no listener left after three mounts | `desktop/headless.rs::a_click_on_the_canvas_selects_what_the_app_layer_finds_under_it`, `desktop/canvas.rs::a_press_reaches_the_node_under_it_through_the_camera`, `::the_wheel_and_the_pinch_are_camera_actions_the_app_layer_decides`, `::the_size_of_the_canvas_goes_to_the_app_layer_once_the_host_is_laid_out`, `::a_pan_and_a_zoom_move_the_drawn_scene_through_the_camera_and_rebuild_nothing`, `desktop/canvas_overlay.rs::a_free_node_follows_the_pointer_and_a_cancelled_drag_leaves_the_file_as_it_was`, `::a_drag_of_a_handle_shows_the_box_the_resize_would_leave`, `::the_hover_outlines_the_node_the_app_layer_says_is_under_the_pointer`, `canvas-ui-rune/input.rs::a_pinch_zooms_by_one_plus_the_delta_around_its_point_and_a_collapse_is_not_sent`, `canvas-ui-rune/paint.rs` | partly | The release of a drag and of a resize (the final intent) is not asserted, only the preview and the cancel; zoom limits, device pixel ratio and a touch pinch with two pointers are asked by no Rune test; the listener question has no desktop twin | partly |
| web-e2e/canvas-perf | Frame time of the canvas with generated scenes of N nodes, headless Chromium, software renderer, prints JSON | `desktop/frame_budget.rs::a_pan_and_a_zoom_at_5000_square_nodes_work_nothing_out_and_the_tick_is_measured`, `::the_same_with_rounded_corners`, `::the_same_with_boxes_that_are_elements_of_their_own`, `::a_window_with_no_input_commits_no_view_in_sixty_seconds_at_60_hz`; `meldframe-measure c4` | partly | The CPU part of a tick only, nothing presented; the C4 limits are not shown to hold (rounded and rich files miss the 20 ms maximum in the release run of the E8.3.2 note); no real GPU | partly |
| web-e2e/canvas-shot | Pictures of the canvas harness for a person to look at | `snap/cli.rs::the_png_is_written_and_stable_where_a_software_adapter_is_named` is the same aid | n/a (proposed) | Asserts nothing: it takes pictures; `meldframe-snap <state> --png FILE` is the Rune aid | n/a (proposed) |
| web-e2e/editor-e2e † | The editor against a real server: loads the saved file; an agent's change appears; a click selects; a drag moves, one undo; resize is one change; R draws one node; Delete and undo; double click edits text; the panels by name; typed values and opacity as a percent; tool buttons and keys; 24 px buttons; a refused delete shows a notice; another actor's marker; an agent's capture over MCP; server away and back; image fill fit; a frame preset; the Variant button | `desktop/net.rs::the_window_loads_the_file_and_goes_live`, `::a_click_selects_and_move_reaches_the_server_and_comes_back_confirmed`, `::a_cut_socket_shows_as_offline_and_a_change_made_meanwhile_arrives_after_the_reconnect`, `::a_change_of_another_actor_made_while_the_socket_was_cut_shows_after_the_reconnect`, `::a_wrong_token_shows_as_a_refusal_and_the_window_stays_offline`, `desktop/headless.rs::move_and_undo_send_the_actions_the_app_layer_defines`, `desktop/keys.rs::every_key_of_the_table_that_the_app_answers_works_through_the_window_with_control`, `desktop/text_field.rs::typing_and_command_return_make_one_op_and_the_undo_button_takes_it_back`, `desktop/incoming.rs::an_uploaded_image_fills_the_node_it_was_for_as_one_step_the_person_can_undo`, `editor-layout-rune/layout.rs::a_press_on_a_tool_sends_set_tool_and_the_pressed_state_follows_the_app_layer`, `desktop/design_properties.rs::a_number_typed_in_a_field_and_committed_is_one_op_that_the_app_layer_makes_of_the_same_text` | partly | A drag's commit, a resize, drawing with R, the notice of a refused Delete (the shell drops the app layer's events; the Delete key itself is pressed through the window by `desktop/keys.rs`, which compares the shell with an app layer told the same key), the panels by name other than Layers, Properties and Variables (the Activity and Export parts), capture over MCP, presets and Variant are asked by no Rune test through a window; the net tests skip without the server binary | partly |
| web-e2e/ellipse-e2e † | Ellipse tool: key E and the tool bar button; a drag makes one ellipse node with the defaults; the selection; one undo; the pixels of the pill; the button for a keyboard or screen reader user; the palette | `editor-layout-rune/a11y.rs::every_control_has_a_name_a_button_role_and_a_hit_area_of_24_points_or_more`, `::the_keyboard_visits_the_controls_in_the_order_of_the_layout_and_the_ring_shows` (lists `tool-ellipse`), `desktop/overlays.rs::a_press_on_a_row_runs_it_and_a_press_on_the_scrim_closes_the_palette` (the `option-tool-ellipse` row sets the tool) | partly | No Rune test draws with the Ellipse tool or checks the node, its selection, one undo or the pill's pixels; key E is pressed only by the walk of the whole key table in `desktop/keys.rs`, which names no tool | not covered |
| web-e2e/layout-interaction-e2e † | On a laid-out canvas: a drop above a sibling reorders and shows the insertion line; a drop on the page reparents; a handle on a hug frame fixes that axis; a north-west handle keeps the origin; an arrow key along the flow moves one place; a block drag; x and y of a flow child disabled; the layout switch is remembered | `desktop/canvas_overlay.rs::a_drag_of_a_flow_child_shows_the_insertion_line_and_no_node_follows`, `properties-ui-rune/typed.rs::the_position_of_a_flow_child_takes_no_edit_while_the_layout_decides_it`, `properties-ui-rune/golden.rs::a_child_of_the_flow_has_its_position_locked_and_a_note_on_the_hug` | partly | Reorder and reparent on release, the hug handle, the north-west handle, the block drag and the arrow key on a flow child are asserted by no Rune test; there is no layout switch in the shell | not covered |
| web-e2e/m1-claude-demo | The M1 demonstration with a real MCP client as the agent and the browser editor as the person | none | not covered | A demonstration, not a test. Its release check (`AGENTS.md`, Release) runs on the legacy editor; no script runs that flow on the Rune editor. E8.3.12 box 3 is the owner's demo | not covered |
| web-e2e/m1-demo | The M1 demonstration of `docs/epics.md` in the browser editor against the real server, with a second token for an agent speaking MCP | none | not covered | As above | not covered |
| web-e2e/measurer-e2e | The host text measurer with real Inter: a hug text box equals Pixi's width within 1 px, the weight reaches the width, the scene is laid out again once the fonts load | `meldframe-text-rune/measurer.rs::the_weight_reaches_the_width`, `::the_width_and_the_height_are_whole_pixels_rounded_up_and_the_exact_one_is_below`; `meldframe-measure c2` plugs the Rune measurer into the layout conformance suite against `tools/measure/data/chromium_text_table.json` | partly | The width against Chromium is a measurement run (`c2`), not a cargo test; equality with Pixi has no twin; the layout again after fonts load is asked by no test | not covered |
| web-e2e/shadow-e2e † | Pixels of shadows: hard (offset, spread, negative spread, order of two, radius, circle, clip, opacity) within 4/255; blurred against CSS within 20/255; other zooms; in a capture at 1x and 2x; cut out of the node's own box | `canvas-ui-rune/rich_pixels.rs::shadows_are_behind_in_the_model_order_and_a_clip_does_not_cut_its_own_shadow`, `::known_gap_a_translucent_box_shows_its_shadow_through_where_the_web_canvas_shows_the_page`, `canvas-ui-rune/rich_fade.rs::the_shadow_of_a_faded_box_is_faded`, `canvas-ui-rune/rich_tree.rs::the_shadows_of_a_clipping_frame_are_not_inside_its_clip` | partly | Spread, negative spread, radius and circle are not probed; a blurred shadow against CSS is not probed (C3 is not measured); no capture; the cut out of the node's own box is a recorded known gap | not covered |
| web-e2e/shadow-perf | Frame time of a canvas full of blurred shadows (10, 100, 500 cards) against hard shadows and none | none (related: `desktop/frame_budget.rs::the_same_with_boxes_that_are_elements_of_their_own`, a rich file at 5,000 boxes) | not covered | No test times blurred cards against hard and none | not covered |
| web-e2e/text-edit-e2e | A text being edited against a real server: the field, the notice of a node someone else deleted while its field was open, the undo button; begin, commit and cancel are the app layer's | `desktop/text_field.rs::two_quick_clicks_on_a_text_node_begin_an_edit_and_the_field_is_at_the_node`, `::two_quick_clicks_on_a_rectangle_begin_nothing`, `::typing_and_command_return_make_one_op_and_the_undo_button_takes_it_back`, `::escape_closes_the_field_and_the_draft_is_not_in_the_file`, `::a_node_deleted_by_someone_else_closes_the_field_with_text_marked_and_no_op_is_sent`, `text-edit-ui-rune/compose.rs::the_converted_text_is_one_commit_with_the_whole_text_and_one_undo_step`, `text-edit-ui-rune/field.rs::a_commit_of_the_text_the_edit_began_with_is_sent_and_makes_no_op_and_no_undo_step` | partly | The notice of the deleted node is not shown (the shell shows no event); a change of the node by someone else with the field open: unverified; no real server and no real input method (the tests send `Ime` events; `docs/rune-text-field-ime-manual.md` is written and has not been run) | not covered |
| web-e2e/token-loop-canvas-e2e | The canvas and the exported page draw the same bound values (fill, radius, opacity) within 4/255, after an import and after `setVariableValue` | none | not covered | No Rune test draws a bound value or compares it with an export | not covered |
| web-export/export-e2e † | The Export section and dialog: PNG at the scales with file name and pixel size, a scale over the area limit refused, the HTML and the report, copy, download, the dialog opened again on the HTML tab, an agent's change in the open dialog, Escape, the focus in and back | `export-ui-rune/section.rs::a_frame_too_large_for_the_scale_says_so_with_the_scale_that_fits_and_cannot_be_exported`, `::export_as_png_asks_the_app_layer_and_the_effect_is_the_plan_it_made`, `export-ui-rune/dialog.rs::the_dialog_opens_on_the_frame_with_its_name_its_description_and_the_html_the_app_layer_built`, `::the_report_names_what_the_export_left_out_by_node_and_code`, `::copy_puts_the_whole_html_on_the_clipboard_and_save_hands_the_dialog_its_name_its_type_and_its_bytes`, `export-ui-rune/dialog_follow.rs::a_dialog_opened_again_starts_on_the_html_tab_shows_the_html_and_says_nothing`, `::an_open_dialog_follows_an_agents_change_to_the_frame_and_keeps_the_tab_and_the_file_shown`, `export-ui-rune/dialog_focus.rs::the_focus_goes_back_to_the_button_that_opened_the_dialog_by_each_way_it_closes`, `::one_escape_closes_the_dialog_also_straight_after_it_opened_and_a_press_outside_closes_it` | partly | No shell mounts the section or the dialog; Save and Copy run on the memory adapters, no native file dialog or clipboard exists; the PNG is not produced, so its name, size and bytes are not checked; the header Close is 20 by 20 points (recorded gap) | not covered |
| web-feedback/feedback-e2e | What the editor says about itself: banners (connection lost, down, the page no longer agrees with the file, the canvas cannot start), the toast, the empty state of a file with no frame, the error page; sockets cut with Playwright | `desktop/headless.rs::the_status_shows_the_connection_state_of_the_app_layer`, `desktop/net.rs::a_cut_socket_shows_as_offline_and_a_change_made_meanwhile_arrives_after_the_reconnect`, `::a_wrong_token_shows_as_a_refusal_and_the_window_stays_offline`, `layers-ui-rune/panel.rs::a_file_with_no_node_says_nothing_is_here_yet` | partly | The status line only: no banner, toast, error page or canvas-cannot-start message exists in the shell (`Event::Refused` and `Event::Diverged` are dropped by `State::act`) | partly |
| web-panels/activity-e2e † | The Activity panel with a second token for an agent: lanes, batches with notes sent over MCP, touch rings, Accept, Needs review and Clear with the tab count, the refused review of the agent, Revert, checkpoints and Restore, a reload | `activity-ui-rune/panel.rs::a_lane_says_who_it_is_what_it_is_doing_and_how_much_it_did`, `::a_batch_says_its_number_how_far_it_got_when_and_what_it_did`, `::the_note_is_quoted_and_attributed_to_its_full_actor`, `::each_review_button_sends_its_own_state_for_its_own_batch`, `::the_review_buttons_show_only_to_a_person_who_may_review_and_only_for_the_other_states`, `::the_count_to_review_is_on_screen_as_the_number_or_unknown_and_nothing_for_zero`, `activity-ui-rune/question.rs::revert_asks_the_question_with_its_words_and_the_focus_on_cancel`, `::escape_cancels_and_the_focus_goes_back_to_revert`, `activity-ui-rune/app.rs::a_review_button_asks_the_app_layer_which_asks_the_server`, `::restore_goes_through_the_question_of_the_app_layer_and_back`, `activity-ui-rune/a11y.rs::the_count_on_the_activity_tab_is_a_number_or_says_it_is_unknown`, `desktop/design_activity.rs::the_tab_opens_by_a_press_on_its_name_and_asks_the_app_layer_for_the_newest_batches`, `::a_batch_of_another_actor_shows_in_its_lane_and_the_count_is_on_the_tab`, `::revert_asks_its_question_with_the_focus_on_cancel_and_cancel_gives_the_focus_back`, `::restore_goes_through_the_question_and_create_checkpoint_asks_the_transport`, `::the_question_stays_when_the_card_folds_and_goes_when_the_tab_changes` | partly | Touch rings are not drawn on the canvas; the editor root (which the shipped binary does not open) mounts the panel and the real app layer holds the question, but the server's answers are made up (no server, no MCP-sent batches, no reload) and the status line is not cleared by time; times are UTC with no zone label (until a host sets an offset, which nothing does yet); a count of four digits or more overflows the Design header; the palette can open over the Revert question (the app layer lets both be open) | not covered |
| web-panels/border-remove-e2e † | Remove border: shown only with a border; one op, the command of the width field; the canvas; one undo; the focus on the width field; Enter on the button; an agent's command gives the same node | `properties-ui-rune/decoration.rs::remove_sends_the_width_zero_as_typed_text_keeps_the_focus_on_the_width_field_and_is_one_undo_step`, `properties-ui-rune/names.rs::the_mini_remove_buttons_of_the_border_and_of_a_gradient_stop_are_named_and_reach_the_hit_area`, `meldframe-ui-rune/keyboard.rs::space_and_return_both_press_a_button` | partly | The canvas after the removal and an agent's command are not asserted; the button's absence on a node that has no border is asserted by `properties-ui-rune/decoration.rs::the_position_of_a_border_shows_only_with_a_border_and_a_choice_sends_it`; the editor root mounts the panel (`desktop/design_properties.rs`), which the shipped binary does not open | not covered |
| web-panels/checkpoints-e2e † | Checkpoints against Postgres: a run start with no editor open, the list read on load, a manual checkpoint (name checked, field emptied), a reload keeps the list, a restore, a revert waits for its row, two editors see the same list | `activity-ui-rune/checkpoints.rs::restore_asks_the_question_for_that_checkpoint`, `activity-ui-rune/app.rs::restore_goes_through_the_question_of_the_app_layer_and_back`, `activity-ui-rune/question.rs::restore_asks_for_the_checkpoint_and_goes_ahead_only_for_it`, `activity-ui-rune/message.rs::a_checkpoint_that_was_made_is_said_and_nothing_else_is_said_for_a_dispatch_with_no_news`, `meldframe-net/live.rs::the_routes_of_the_batches_the_assets_and_the_checkpoints_are_answered_by_the_server` | partly | Create checkpoint sends an empty label (the name field needs the typed text path); no reload, no second editor, no revert waiting for its row; one answer for each route, the POST and state routes are not run against the server | not covered |
| web-panels/hostile-names-e2e | Rule U9: node names with U+202E and U+200B and an actor outside the BMP; the Layers panel, the Variables panel and manage view (mode name), Import and Export variables dialogs, the properties, the lane, the touch ring, the Export dialog and its saved file names, the error page | `layers-ui-rune/hostile.rs::a_hostile_name_is_drawn_clean_in_the_row_the_label_and_the_description`, `::the_actor_is_the_clean_name_of_the_agent_with_the_tone_of_the_app_layer`, `properties-ui-rune/hostile.rs::a_hostile_name_is_the_clean_name_of_the_app_layer_in_the_field_and_the_tree`, `variables-ui-rune/hostile.rs::a_hostile_mode_name_is_the_clean_name_of_the_app_layer_in_the_switch_and_the_name_of_the_field`, `variables-ui-rune/import.rs::what_a_file_says_in_a_name_or_a_report_never_holds_a_hidden_character`, `activity-ui-rune/app.rs::a_hostile_name_reaches_the_panel_clean_or_not_at_all`, `export-ui-rune/dialog_hostile.rs::the_title_the_description_the_report_and_every_label_of_the_dialog_carry_clean_names`, `::the_files_are_saved_under_clean_names_the_html_the_stylesheet_and_the_png`, `snap/editor.rs::hostile_names_reach_the_tree_clean` | partly | The touch ring is not drawn; there is no error page; the exported text of Export variables does not exist; the mode name in the manage view: unverified | not covered |
| web-panels/image-fill-e2e † | Image fill: PNGs uploaded through `POST /v1/assets`; the picker's tiles, keyboard, the fill on the server, the canvas, the fit, Change image, a failed thumbnail and Retry, one undo, Load more, another workspace sees none | `properties-ui-rune/image.rs::the_image_type_opens_the_picker_which_says_it_is_loading_and_then_lists_the_tiles_with_a_name`, `::a_tile_chooses_the_image_with_no_fit_and_the_app_layer_closes_the_picker_and_the_focus_goes_to_the_type`, `::change_image_opens_the_picker_again_and_marks_the_tile_of_the_image_the_node_has`, `::the_fit_is_a_choice_that_keeps_the_image_and_sends_nothing_for_the_fit_it_has`, `::return_on_a_tile_chooses_it_and_escape_and_the_close_button_close_the_picker_and_return_the_focus`, `::a_failed_list_says_why_and_try_again_asks_again_and_an_empty_workspace_says_so`, `::load_more_asks_for_the_next_page_says_it_is_loading_and_the_cap_is_noted`, `desktop/incoming.rs::an_uploaded_image_fills_the_node_it_was_for_as_one_step_the_person_can_undo` | partly | Thumbnails are not fetched, so a failed thumbnail and Retry are not asked; the canvas draws an image only after a host settles its asset and none does; the workspace rule is the server's; no shell mounts the picker | partly |
| web-panels/layers-e2e | The Layers panel: the rows list the nodes, a click selects, fold and unfold, the marker of who changed a node | `layers-ui-rune/panel.rs::the_rows_are_the_app_layers_in_its_order_with_its_names`, `::a_press_on_a_row_selects_the_node_and_the_row_is_filled`, `::the_disclosure_folds_and_unfolds_the_children_and_selects_nothing`, `::another_actors_change_shows_its_name_and_the_dot_of_its_tone_and_your_own_shows_none`, `snap/editor.rs::the_layers_panel_shows_the_rows_of_the_app_layer_in_the_left_card`, `::a_press_on_a_row_and_on_a_disclosure_change_the_app_state_in_the_dump` | covered | None for the questions of the script; the panel is in the editor root, which the shipped binary does not open yet | not covered |
| web-panels/pixels-activity-e2e | The Svelte and the React copy of the Activity panel, side by side on one file, compared pixel by pixel | none | n/a (proposed) | Compares the two legacy copies with each other; Rune has one copy, held by goldens (`activity-ui-rune/goldens.rs`) | n/a (proposed) |
| web-panels/pixels-e2e | The Svelte and the React copy of Layers, Variables, Properties, image picker, canvas, manage dialog and the Import and Export variables dialogs compared pixel by pixel | none | n/a (proposed) | As above | n/a (proposed) |
| web-panels/properties-e2e | The Properties panel: fields send what is typed; a value the file does not take sends nothing and the field shows the file's value; Escape puts it back; a field is new for the next node; sections follow the kind of node; a section's controls change the node, one undo; fields follow an agent's change | `properties-ui-rune/typed.rs::every_field_of_the_first_sections_sends_what_was_typed_as_a_typed_action_and_nothing_else`, `::a_text_the_app_layer_refuses_puts_the_value_back_and_is_not_asked_again_on_leaving`, `::escape_puts_the_value_back_and_nothing_is_sent`, `::a_draft_does_not_follow_the_selection_to_another_node`, `::a_change_from_elsewhere_shows_in_the_field`, `properties-ui-rune/golden.rs::a_frame_with_a_row_layout_has_mixed_padding_and_the_other_choices`, `properties-ui-rune/appearance.rs::the_opacity_is_shown_as_a_whole_percentage_and_a_typed_percentage_is_the_app_layers_to_hold_to_its_range`, `properties-ui-rune/shadow.rs::add_sends_the_add_up_to_the_limit_of_the_app_layer_and_is_disabled_there`, `::remove_sends_the_remove_of_its_own_shadow_and_the_blocks_follow_the_app_layer`, `desktop/design_properties.rs::a_number_typed_in_a_field_and_committed_is_one_op_that_the_app_layer_makes_of_the_same_text`, `desktop/design_properties.rs::a_text_the_app_layer_refuses_is_put_back_in_the_field_and_sends_no_op`, `desktop/design_properties.rs::what_another_actor_changed_shows_in_the_field_even_while_a_text_is_being_typed_in_it`, `desktop/design_properties.rs::a_selected_rectangle_has_its_properties_in_the_right_card_and_nothing_selected_has_the_empty_state` | partly | One undo is asserted for a field, the gradient types and Remove border, not for the layout direction, Clip content or the shadow buttons; no server; the editor root mounts the panel and a field's commit and an agent's change are asked through its window, but one undo is not (`desktop/design_properties.rs`); the shipped binary does not open the editor root | not covered |
| web-panels/properties-fields-e2e | Each field and control of the sections (Gap, Padding, Align, sizing, margins, Absolute, radius, font size, fill type, gradient, border, shadow, bind buttons, Detach), each read back from the server and undone once | `properties-ui-rune/appearance.rs::the_margin_the_opacity_and_the_radius_send_what_was_typed_as_a_typed_action_and_nothing_else`, `properties-ui-rune/decoration.rs::the_font_size_and_the_border_send_what_was_typed_as_a_typed_action_and_nothing_else`, `properties-ui-rune/fill.rs::the_colour_and_the_gradient_send_what_was_typed_as_a_typed_action_and_nothing_else`, `::add_and_remove_send_their_own_action_and_the_limits_of_the_app_layer_disable_them`, `properties-ui-rune/shadow.rs::every_part_of_a_shadow_sends_what_was_typed_as_a_typed_action_and_nothing_else`, `properties-ui-rune/bind.rs::a_row_binds_the_field_and_the_app_layer_closes_the_picker`, `properties-ui-rune/appearance.rs::detach_sends_the_unbind_the_field_comes_back_and_the_focus_goes_to_it` | partly | The node is read back from the app layer, not a server; one undo for each control is not asserted (see properties-e2e); the editor root mounts the panel (`desktop/design_properties.rs`), which the shipped binary does not open; only the width field is driven through the window | not covered |
| web-panels/text-style-e2e | Font weight and text alignment (pointer and keyboard), Clip content of a frame: the server, the canvas ink, one undo each, a value the file does not take sends nothing, a weight of 450 refused with 422, hit sizes and labels | `properties-ui-rune/decoration.rs::the_weight_menu_opens_lists_the_nine_weights_and_a_row_sends_the_weight_and_closes`, `::the_row_of_the_weight_the_node_has_sends_nothing_and_escape_closes_the_menu`, `::the_alignment_is_a_choice_that_sends_the_alignment_and_names_what_it_aligns`, `properties-ui-rune/appearance.rs::the_switches_ask_for_the_other_value_and_follow_the_app_layer` (Clip content), `properties-ui-rune/names.rs::every_focusable_control_has_a_name_a_role_and_a_hit_area_of_24_or_more` | partly | The canvas ink of a weight, an alignment and a clip is not asserted (the canvas draws no text); the 422 is the server's; the text field does not apply a node's alignment | not covered |
| web-panels/variables-e2e † | The Variables panel and the mode switch: a frame bound to a variable, switching the mode redraws it on the canvas, the bind picker | `variables-ui-rune/modes.rs::a_mode_is_chosen_with_a_click_or_the_arrows_and_the_values_and_names_follow_the_app_layer`, `::leaving_a_field_commits_it_for_the_mode_it_showed_and_the_switch_then_shows_the_other_mode`, `variables-ui-rune/bind.rs::a_press_binds_the_field_and_a_second_press_lets_it_go`, `properties-ui-rune/bind.rs::the_picker_opens_and_closes_with_the_app_state_whoever_asks`, `::a_row_binds_the_field_and_the_app_layer_closes_the_picker`, `desktop/design_variables.rs::the_section_is_in_the_right_card_above_the_properties_panel_with_or_without_a_selection`, `desktop/design_variables.rs::a_value_typed_and_committed_is_one_op_that_the_app_layer_makes_of_the_same_text`, `desktop/design_properties.rs::the_bind_picker_opens_from_its_button_and_closes_with_escape_and_the_focus_goes_back` | partly | The redraw of a bound frame on the canvas is asked by no Rune test (no canvas test uses a variable); the editor root mounts the panel (`desktop/design_variables.rs`), which the shipped binary does not open | not covered |
| web-shell/layout-e2e | The layout at 1440x900 and 1280x800 in both themes: boxes of the Layers card, the right card, the tool bar, no overlap; Option+1, Option+2 and `?` | `editor-layout-rune/layout.rs::the_cards_the_canvas_and_the_bar_sit_where_the_design_puts_them`, `::the_activity_tab_is_wider_and_the_canvas_gives_way`, `::option_1_and_option_2_as_key_actions_of_the_app_layer_fold_and_open_the_cards`, `editor-layout-rune/measure.rs::the_bar_of_the_design_clears_both_open_cards_at_1440_and_1280_even_on_the_activity_tab`, `snap/editor.rs::the_regions_of_each_size_are_the_ones_of_the_design`, `editor-layout-rune/layout.rs::a_press_on_a_tab_is_set_tab_and_the_card_follows_the_app_layers_tab`, `::the_tabs_and_the_toggle_fit_the_header_of_both_widths_and_the_count_is_in_the_name_of_the_tab`, `desktop/overlays.rs::the_question_mark_opens_the_sheet_and_closes_it_and_escape_does_too` | partly | A count of four digits or more on the Activity tab overflows the 288 point Design header (the kit's badge has no capped form); no light theme is drawn (`editor::view` hard-codes dark); the tool buttons are the kit's 28 point button at 64 wide, not 36 px; the Option keys are asserted as `Action::Key`, the shell's key route is walked by `desktop/keys.rs` without naming them | not covered |
| web-shell/palette-e2e | The New frame menu and the command palette (boxes of the preset's size) and, on the editor, the Export entry and its focus, Ctrl+K over the Export dialog, in a field and in the text editor | `command-ui-rune/palette.rs::control_or_command_and_k_is_not_the_fields_and_reaches_the_window`, `::an_entry_that_opens_the_shortcut_sheet_hands_the_focus_on_and_it_ends_where_the_palette_was_opened_from`, `desktop/overlays.rs::control_or_command_and_k_opens_the_palette_with_the_focus_in_its_field_and_again_closes_it`, `::a_new_frame_from_the_palette_is_centred_on_the_middle_of_the_view`, `desktop/text_field.rs::opening_the_palette_over_an_edit_commits_the_draft_by_the_blur_and_the_palette_key_still_reaches_the_app_layer` | partly | The New frame menu of the bar does not exist; the preset sizes are not asserted; no Export dialog in the shell, so the Export entry and Ctrl+K over it are not asked | not covered |
| web-variables-io/io-dialog-e2e | The shell of the Export and Import variables dialogs: name and description, where the focus starts, Tab and Shift+Tab, scrim and scroll lock, the three ways to close, focus return, keys typed are text | `variables-ui-rune/import.rs::tab_visits_the_field_the_file_chooser_and_the_buttons_that_can_be_used_and_stays_in_the_dialog`, `variables-ui-rune/import_edges.rs::every_way_to_close_the_dialog_closes_it_once_and_keeps_the_text`, `::a_press_inside_the_dialog_does_not_close_it`, `meldframe-ui-rune/focus.rs::a_dialog_traps_the_focus_for_tab_and_shift_tab_and_the_page_under_it_takes_no_press`, `::a_dialog_is_a_modal_named_for_its_title_with_its_description_and_a_close_button`, `desktop/design_variables.rs::the_import_dialog_opens_from_its_button_imports_the_text_as_one_batch_and_closes_with_its_button`, `desktop/design_variables.rs::delete_and_an_arrow_pressed_on_a_button_inside_a_dialog_do_nothing_to_the_selection_behind_it`, `crates/app/meldframe-app/tests/key_dialog_focus.rs::delete_the_arrows_and_the_tool_letters_do_nothing_to_the_selection_behind_an_open_dialog` | partly | The Export variables dialog is not built; the Import dialog's focus return to its button is asserted in the shell's window for its Close button only (`desktop/design_variables.rs`); there is no page scroll to lock | not covered |
| web-variables-io/io-e2e † | Export variables (CSS text with the `:root` block and a rule per mode, follows a change, copy, download as `variables.css`) and Import variables (paste, one undo, the report, a second import refused, text with no variable, 51 variables refused, the file chooser, a file too large) | `variables-ui-rune/import.rs::a_pasted_text_is_imported_as_typed_with_its_result_and_one_undo_takes_it_back`, `::the_report_lists_what_was_left_out_with_a_key_made_of_what_it_is_about`, `::a_text_of_more_than_50_variables_is_refused_with_the_pointer_to_import_tokens_and_nothing_is_added`, `::a_second_import_of_the_same_names_is_refused_naming_the_first`, `::a_text_with_no_variable_says_so`, `variables-ui-rune/import_file.rs::choose_a_file_asks_the_host_and_the_file_it_read_fills_the_field_with_a_note`, `variables-ui-rune/import_words.rs::a_file_is_read_up_to_the_cap_and_the_help_names_the_limit_it_was_given`, `desktop/design_variables.rs::the_import_dialog_opens_from_its_button_imports_the_text_as_one_batch_and_closes_with_its_button`, `desktop/design_variables.rs::choose_a_file_does_nothing_yet_the_dialog_stays_as_it_was_and_nothing_is_sent` | partly | The whole export half is not built; no os adapter reads a file for the chooser (the host's answer is made up in the tests, and in the editor root Choose a file does nothing); the Export variables dialog is not drawn, so its button changes nothing the person sees (`desktop/design_variables.rs::export_variables_reaches_the_app_layer_and_no_dialog_is_drawn_for_it_yet`) | not covered |
| web-variables/manage-dialog-e2e | The shell of the manage dialog: name and description, focus, Tab, scrim and scroll lock, the three ways to close, focus return | `variables-ui-rune/manage.rs::the_view_is_open_when_the_app_layer_says_so_with_its_collections_and_the_one_chosen_is_on`, `::every_control_of_the_open_view_has_a_name_a_role_and_a_hit_area_of_24_or_more_in_both_themes`, `::the_close_button_of_a_kit_dialog_is_20_points_which_is_a_known_gap`, `meldframe-ui-rune/focus.rs::escape_closes_a_dialog_and_the_focus_goes_back_to_its_opener_whichever_way_it_closes`, `desktop/design_variables.rs::the_manage_view_opens_from_its_button_and_closes_with_escape_and_the_focus_goes_back`, `desktop/design_variables.rs::the_dialogs_stay_when_the_card_folds_or_the_tab_changes`, `desktop/design_variables.rs::delete_and_an_arrow_pressed_on_a_button_inside_a_dialog_do_nothing_to_the_selection_behind_it`, `crates/app/meldframe-app/tests/key_dialog_focus.rs::delete_the_arrows_and_the_tool_letters_do_nothing_to_the_selection_behind_an_open_dialog` | partly | The focus return to Manage is asserted in the shell's window for Escape only (`desktop/design_variables.rs`), and for each way to close on the kit's own fixture; the header Close is 20 points (recorded gap) | not covered |
| web-variables/manage-e2e † | The manage view: add a collection, a mode and variables; a name checked before anything is sent; rename of each of the three (one op, one undo, ids and bindings stay, focus back); the question before a removal with Detach and Cancel; one undo of a detach | `variables-ui-rune/manage.rs::the_name_of_a_new_collection_is_sent_as_it_is_typed_and_checked_in_the_field_before_anything_is_added`, `variables-ui-rune/manage_detail.rs::a_mode_is_added_after_the_last_with_the_values_of_the_mode_picked_and_a_variable_with_its_type`, `variables-ui-rune/manage_edit.rs::rename_opens_a_field_with_the_name_as_it_is_and_return_makes_one_rename_and_the_focus_goes_back`, `::a_mode_and_a_collection_are_renamed_in_place_and_the_first_mode_says_it_is_the_default`, `variables-ui-rune/manage_remove.rs::removing_an_unused_variable_asks_first_with_the_focus_on_cancel_and_cancel_gives_the_focus_back`, `::a_used_variable_is_detached_with_its_uses_and_one_undo_puts_it_all_back`, `desktop/design_variables.rs::the_manage_view_opens_from_its_button_and_closes_with_escape_and_the_focus_goes_back` | partly | A binding staying after a rename: unverified; the editor root mounts the view and opens it from its button (`desktop/design_variables.rs`), which the shipped binary does not open; nothing else of the script is driven through the window | not covered |

## Web column, rows that are not `not covered`

Every row not listed here is `not covered` on the web: the Rune web build opens the bar, so it has none of the panels, dialogs or
menus those scripts ask about, and no web script asks them. The scripts named are in `frontends/rune/apps/web-rune/scripts/`.

| Script | Web status | What asks it in the web build | Gap |
|---|---|---|---|
| canvas-e2e | partly | `smoke.mjs` (a click on a box selects it; the overlay appears in the tree); `wheel-and-frames.mjs wheel` (a wheel moves or scales the selection overlay) | Drag, resize, hover, pinch, zoom limits, device pixel ratio and a start without WebGL are asked by no script; Chromium only |
| canvas-perf | partly | `wheel-and-frames.mjs frames` (frame gaps for 5,000 and 20,000 nodes, pan and zoom) | Prints, judges nothing; software GL; Chromium only |
| editor-e2e | partly | `smoke-live.mjs` (load, Connected, Move as one POST, a second page shows it, the socket killed and replayed, an unknown file opens empty), `live-e2e.mjs` (the cursor, a server that stays down, an op in flight, a refused token, no token in the page), `intake-e2e.mjs` (paste and drop of a file fills the selected shape, one undo) | The bar only: no drag, resize, draw, Delete, panels, text edit, capture, presets; needs the server binary |
| feedback-e2e | partly | `smoke-live.mjs` and `live-e2e.mjs` read the status words (Connected, leaving Connected, the app's refusal) | `feedback-ui-rune` draws them headless (behaviour, goldens, a11y, glossary, hostile text; E8.3.3) and nothing mounts it: no banner, toast, empty state or error page in the web or the desktop build |
| image-fill-e2e | partly | `intake-e2e.mjs` (an uploaded image fills the node on the server, one undo, the 10 MiB limit, a refused file) | The picker, its tiles, the fit and Retry are not in the web build |
| export-e2e | not covered | related: `io-e2e.mjs` (the Blob download, the clipboard from a click, an external link, what is refused) is the browser half of copy and download | The Export section and dialog are not in the web build |
| states-e2e | not covered | related: `a11y.mjs` reads the ring, the names and the disabled state of the two bar buttons | No `/?states` page; two buttons only |

## Checks of the Rune web build that have no legacy twin

They answer E8.4.2 to E8.4.5. All run in Chromium only; none runs WebKit or Firefox itself; the `rune` job of pull request CI lints
the crate for wasm32 and runs none of them (the size check has its own workflow, `rune-size.yml`, not a required check).

| Script | What it asserts | Not covered |
|---|---|---|
| `smoke.mjs` | The tree of the bar and the accessibility mirror, a click selecting a box, no console error, the wasm size and time to the first frame printed | No server, no panels |
| `smoke-live.mjs` | The live page against the real server, bounds on connect time and idle timers (E8.4.2 slice 3) | Chromium, loopback only |
| `live-e2e.mjs` | Reconnect proof: cursor, server down, op in flight, token never in the page | Not run in CI |
| `intake-e2e.mjs`, `io-e2e.mjs` | Paste and drop of files within the server's caps; Blob download, clipboard and link from a click | Not run in CI; no browser drag from the machine |
| `a11y.mjs` | The mirror tree, Chromium's accessibility tree, the keyboard path; Enter not pressing a button is asserted as a gap | No panels, node list or toolbar role; no WebKit, Safari or VoiceOver (manual script `docs/rune-web-a11y-ime-manual.md`, not run) |
| `support.mjs` | Which page each browser gets (supported, Firefox, mobile), no wasm requested by a refused one | Detection by user agent on Chromium; the Safari smoke of E8.4.3 is not run |
| `size-budget.mjs` | The gzip wasm is at most 5,000,000 bytes and grew at most 5% over the base baseline unless the description has `Size growth:` | Not a required check |
| `load-times.mjs` | First sign of the file and an interactive editor, cold and warm, unthrottled and 4G, Rune next to the legacy client | The bar of 1.5 times is for the owner to confirm; software GL |
| `wheel-and-frames.mjs` | The first wheel after idle (C9 of the spike note), frames at rest, pan and zoom frame times | Latency is to the app's hook, not the present; no real GPU |

## Files in the same directories that are not browser scripts

Outside the count of E8.3.12; listed so that none is dropped without a line. Each is a proposal for the owner.

| File | What it is | Proposed |
|---|---|---|
| web-e2e/token-loop-demo | The token loop over MCP, raw JSON-RPC, no browser | Server and MCP questions no front end changes: not applicable |
| web-e2e/token-loop-assert | Agreement between an import and what is exported: exported CSS holds the values `get_variables` reads, no browser | As above |
| web-e2e/uteke-brand-demo | A demo aid that reads colours from a brand room and imports them; "not a test" in its header | Not applicable |
| web-e2e/zoom, zoom.test | `withinReadout`: the tolerance a browser check gives the whole-percent zoom readout | Goes with the checks that use it |
| web-panels/activity-helpers, pixels-helpers, png-helpers | Helpers of the scripts above | Go with the rows that use them |
| web-tools/scripts/* | Checks of the TypeScript packages (boundaries, frozen, licences, text-rules, ui-literals) | Go with the packages (E8.6); `cargo xtask deps-check`, `ui-literals` and `size-check` read the Rune workspace too |

## Counts at this commit

36 browser scripts (the scripts that launch Chromium), 13 with a dagger.

| | covered | partly | not covered | n/a (proposed) |
|---|---|---|---|---|
| Desktop | 1 | 28 | 4 | 3 |
| Web | 0 | 5 | 28 | 3 |

n/a accepted by the owner: 0. No dagger row is `n/a (proposed)`.

## Rows with no Rune twin yet

Ordered by how many dagger rows (box 1 of E8.3.12) each item holds back, then by rows, because E8.6.2 needs E8.3.12 and E8.4.6.

1. No shell mounts the Activity and Export panels or the Export variables dialog (activity-e2e †, checkpoints-e2e †, export-e2e †, the
   Export half of io-e2e † and io-dialog-e2e, and the Activity and Export parts of editor-e2e †). The Properties and Variables
   panels, the manage view and Import variables are mounted in the editor root and driven through its window for a typed field, the
   pickers and dialogs and the focus return (E8.3.3, third slice), but no script's row is `covered` for that: the shipped binary
   does not open the editor root, a file cannot be chosen for an import, and most of each script's other questions are still asked
   at the crate seam only.
2. The canvas does not draw text, touch rings or guides and loads no image asset, and the C3 probes are not data (border-e2e †,
   shadow-e2e †, image-fill-e2e †, activity-e2e †, variables-e2e † for the mode redraw, text-style-e2e, token-loop-canvas-e2e).
3. Gestures and drawing through a window: the release of a drag and a resize, draw, Delete and its refused notice, the Ellipse tool,
   reorder and reparent (editor-e2e †, ellipse-e2e †, layout-interaction-e2e †, canvas-e2e).
4. The Export variables dialog, and a native file read, file dialog and clipboard adapter (io-e2e †, io-dialog-e2e, export-e2e †).
5. The M1 flow on the Rune editor (m1-demo, m1-claude-demo): the Release section of `AGENTS.md` runs `m1-claude-demo.mjs` on the
   legacy editor, and E8.3.12 box 3 is the owner's demo.
6. Chrome outside the kit: menus of the shell, popup placement, the light theme, the 36 px tool buttons (overlays-e2e,
   states-e2e, layout-e2e, palette-e2e).
7. Messages: banners, toast, empty state, error page, canvas-cannot-start (feedback-e2e, and the error page of hostile-names-e2e). The view exists as `feedback-ui-rune` and is not mounted in any shell yet.
8. Performance and fonts: canvas-perf, shadow-perf, measurer-e2e (the layout again after the fonts load).
9. The web target: WebKit has not run on any check; the web build opens the bar only, so every web row waits on the shells adopting
   the editor root and on E8.4.2 to E8.4.5 closing.

## How to run the gate

From `AGENTS.md`. Rune workspace, from `frontends/rune/` (it picks its own toolchain; pass `--locked`):

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo deny check
cargo test --locked -p meldframe-desktop -p canvas-ui-rune
cargo test --locked -p activity-ui-rune
cargo test --locked -p text-edit-ui-rune
cargo test --locked -p meldframe-ui-rune
cargo test --locked -p meldframe-snap
cargo test --locked -p meldframe-web-rune
```

Tests that need the real server: build it in the main workspace (`cargo build -p meldframe-server`, its own `CARGO_TARGET_DIR`),
then from `frontends/rune/`:

```sh
MELDFRAME_SERVER_BIN=<target>/debug/meldframe-server cargo test --locked -p meldframe-net -p meldframe-desktop
```

`MELDFRAME_REQUIRE_SERVER=1` makes a missing binary a failure. Pixel tests need `VK_ICD_FILENAMES` naming SwiftShader's
`vk_swiftshader_icd.json` (a Playwright Chromium install has one); `MELDFRAME_REQUIRE_GPU=1` makes a missing adapter a failure.

The agent-checkable harness and the measurements, from `frontends/rune/`:

```sh
cargo run --locked -p meldframe-snap -- <state> [--script FILE] [--dump FILE|-] [--png FILE] [--scenes DIR]
cargo run --locked -p meldframe-snap -- --kit <control>:<state>:<theme> [--dump FILE|-] [--png FILE]
cargo run --release --locked -p meldframe-measure -- <meta|c1|...|c10|all> [--out DIR]
```

Repository checks, from the repository root (`cargo xtask` fails inside `frontends/rune`):

```sh
cargo xtask deps-check
cargo xtask ui-literals
cargo xtask size-check --base origin/develop
cargo xtask mm-check --base origin/develop
cargo xtask licences --check
cargo xtask toolkit-swap --graph-only
```

The local Cora agent review of the whole diff is in `CONTRIBUTING.md` (E8.3.12 box 2 names it with the checks above).

The Rune web build, from the repository root (`build.sh` needs the wasm-bindgen CLI of the Rune lock and Python 3.11 or newer;
Playwright comes from `NODE_PATH`):

```sh
bash frontends/rune/apps/web-rune/build.sh [--out DIR] [--scene FILE] [--dev]
just web-rune-smoke
just web-rune-live-smoke
just web-rune-live-e2e
just web-rune-intake-e2e
just web-rune-io-e2e
just web-rune-a11y
just web-rune-support-test
just web-rune-support
just web-rune-size
just web-rune-load-times
just web-rune-frames
just web-rune-scripts-test
just web-rune-proxy-test
just web-rune-glue-lines
```

To find a browser script that has no row, look up each script that launches Chromium; it prints nothing when every one has a row:

```sh
for f in $(git ls-files 'packages/*/scripts/*.mjs'); do grep -q "chromium.launch" "$f" && ! grep -q "$(basename "$f" .mjs)" docs/rune-parity.md && echo "missing: $f"; done
```
