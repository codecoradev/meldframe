#!/usr/bin/env bash
# Mutation check for the replica (E1.1): switch one rule off in the source, run the tests and demand
# that at least one fails, then restore the file. A mutant that survives is reported and fails the run.
#
#   tools/mutation-check-sync.sh            run every mutation
#   tools/mutation-check-sync.sh NAME ...   run the named ones
#   tools/mutation-check-sync.sh --list     print the names
#
# Each mutant runs in two passes. The quick pass stops at the first failing test binary and runs the
# property tests with MELDFRAME_MUTATION_SEEDS seeds (100 by default); most mutants die there in seconds.
# A mutant that survives it gets the full pass (every test, MELDFRAME_SEEDS seeds, 600 by default), so a
# mutant is only reported as surviving when the full suite misses it. The working tree must be clean in
# the files a mutation touches; they are restored with `git checkout`.
#
# WARNING: this script edits source files in the working tree, one mutant at a time. Run it in a
# throwaway worktree (`git worktree add --detach ../mutation-check`, with its own CARGO_TARGET_DIR),
# never in a checkout that holds uncommitted work. It refuses to mutate a file that has local changes
# and restores the file on exit (a trap), but a run that is killed (SIGKILL, a power cut) skips the
# trap and can leave a mutated file and a `<file>.mutation` scratch copy behind: run `git status`,
# put the file back with `git checkout -- <file>` and delete the `*.mutation` file.
#
# Do not run the full list on a laptop: it is 71 mutants at the time of writing (`--list`), each of
# which rebuilds the sync and history crates and runs their tests (the reporter of issue 235 saw about
# 10 mutants in 15 minutes, so one to two hours of full CPU on one machine). Use it with a few names
# for work on the replica and history rules (`tools/mutation-check-sync.sh NAME ...`). The full list
# runs in the `mutation-check` job of the nightly workflow: read that result, or start it with
# `gh workflow run nightly.yml --ref develop`.
#
# Every mutation is one line of tab-separated fields: name, file, sed pattern (# is the delimiter),
# replacement, and what it switches off.
set -uo pipefail
cd "$(dirname "$0")/.."
export CARGO_INCREMENTAL=0
LOGS=${TMPDIR:-/tmp}  # where the logs of a mutant go

# The table is read with `read -d ''`, not `$(cat <<...)`: bash 3.2 (the one macOS ships) looks for the closing parenthesis inside
# a here-document in `$( )` even when the delimiter is quoted, and this table has unbalanced parentheses and quotes.
IFS= read -r -d '' MUTATIONS <<'TABLE' || true
deps-client	crates/core/meldframe-history/src/sync/replica.rs	if kind == OpKind::Edit {	if true {	the replica never names dependencies on an undo or redo
deps-server	crates/core/meldframe-history/tests/sync_sim/server.rs	.any(|d| !self\.idem\.contains_key(&(actor\.to_string(), d\.clone())))	.any(|_| false)	the server accepts an op although a dependency was not applied
cascade	crates/core/meldframe-history/src/sync/replica/rebuild.rs	let alive = !p\.out\.deps\.iter()\.any(|d| dead\.contains(d))	let alive = true	a refused op does not take its dependents with it
per-actor-undo	crates/core/meldframe-history/src/undo/remote.rs	drop_fields(&mut patch, rp);	let _ = rp;	undo keeps its old value for a field another actor wrote after me
put-back	crates/core/meldframe-history/src/undo/runs.rs	if restore && alive && m\.shadow\.strikes < 2 {	if false {	a refused undo or redo does not put the history step back
snapshot-patch	crates/core/meldframe-history/src/undo/remote.rs	node\.apply_patch(rp)	()	a remote edit is not written into the node my undo will add again
replay-undo	crates/core/meldframe-history/src/undo/history.rs	r\.undo_ = undo\.clone();	let _ = \&undo;	a replayed pending op keeps a stale undo
pending-skip	crates/core/meldframe-history/src/undo/remote.rs	|r: &&mut Rec| r\.pending || held\.contains(&r\.id)	|r: \&\&mut Rec| false || held.contains(\&r.id)	a pending rec is rewritten against a remote op that is ordered before it
seq-guard	crates/core/meldframe-history/src/sync/replica.rs	if seq <= self.seq {	if false \&\& seq <= self.seq {	a duplicate server event is not ignored
reparent-survivor	crates/core/meldframe-history/src/undo/remote.rs	let parent_id = ctx\.survivor\.clone();	let parent_id: Option<String> = None;	undo of a move into a deleted parent goes to the top instead of the nearest surviving ancestor
held-recs	crates/core/meldframe-history/src/undo/runs.rs	let hit = |r: &Rec| r\.pending || held\.contains(&r\.id);	let hit = |r: \&Rec| false \&\& r.pending;	the step an undo or redo made from a pending edit is rewritten against a remote op that is ordered before the edit (the redo loses its field)
refresh-run	crates/core/meldframe-history/src/undo/runs.rs	if self\.held_recs()\.contains(&rec) {	if false {	the step an undo or redo made keeps the stale value its op carried
correction	crates/core/meldframe-history/src/sync/replica/rebuild.rs	Some(w) => self\.correct(&w, &lost, &touched),	Some(w) => { let _ = (\&w, \&touched); },	a stale undo or redo that is already on its way is not set right
strip-remote	crates/core/meldframe-history/src/sync/replica/rebuild.rs	p\.intent = p\.intent\.take()\.and_then(|i| without_fields(&i, r));	let _ = r;	a correction is kept for a field another actor wrote after it was made
want-undo	crates/core/meldframe-history/src/sync/replica/rebuild.rs	self\.view\.set_undo(r, own\.unwrap_or(inverse));	self.view.set_undo(r, inverse);	the undo of an edit made after a stale undo is worked out in the stale view
refused-correction	crates/core/meldframe-history/src/sync/replica.rs	!p\.is_correction(),	true,	a refused correction is sent again without end
ideal-persist	crates/core/meldframe-history/src/sync/replica/rebuild.rs	self\.ideal = Some(w);	drop(w);	a stale undo that the server applied is forgotten while a later edit is still pending
ideal-reset	crates/core/meldframe-history/src/sync/replica/rebuild.rs	if dropped > 0 || self\.pending\.is_empty() {	if self.pending.is_empty() {	a refused or dropped op leaves ideal and the correction with what its step would have added
refused-resend	crates/core/meldframe-history/src/sync/replica.rs	(p\.is_correction() && !p\.resent)\.then(	(false \&\& p.is_correction() \&\& !p.resent).then(	a refused correction is not sent once more, so the stale value stays in the confirmed state
resent-flag	crates/core/meldframe-history/src/sync/replica/rebuild.rs	last\.resent = resent;	let _ = resent;	a correction that was sent once more is sent again after its refusal, without end
lost-base	crates/core/meldframe-history/src/sync/replica/rebuild.rs	\.filter_map(|c| left_in_base(&self\.base\.nodes, self\.view\.nodes(), &pend, c))	.filter_map(|_| None::<Command>)	a refused correction whose dependent ops fell is not sent once more
lost-cascade	crates/core/meldframe-history/src/sync/replica/rebuild.rs	if chain && p\.is_correction() && !p\.resent {	if false \&\& chain \&\& p.is_correction() \&\& !p.resent {	a correction that falls with a refused correction is not sent once more
pending-written	crates/core/meldframe-history/src/sync/correction.rs	!written\.contains(k) && 	true \&\&	a resend overwrites a pending edit of the field that holds the same value as the stale one
cap-check	crates/core/meldframe-history/src/sync/replica.rs	self\.check_room()?;	let _ = self.check_room();	a local op, undo or redo is accepted although the queue of pending ops is full
cap-edge	crates/core/meldframe-history/src/sync/replica.rs	match self\.pending\.len() >= self\.max_pending {	match self.pending.len() > self.max_pending {	the cap lets one op more than the maximum in
resync-seq	crates/core/meldframe-history/src/sync/replica/resync.rs	self\.seq = seq;	let _ = seq;	a resync does not move the replica to the sequence number of the snapshot
resync-applied	crates/core/meldframe-history/src/sync/replica/resync.rs	if done\.contains(p\.out\.key\.as_str()) {	if false \&\& done.contains(p.out.key.as_str()) {	an op the snapshot already holds is replayed (and sent) again after a resync
resync-deps	crates/core/meldframe-history/src/sync/replica/resync.rs	let live = !p\.out\.deps\.iter()\.any(|d| dead\.contains(d))	let live = true	after a resync an op whose dependency was dropped is kept
resync-outbox	crates/core/meldframe-history/src/sync/replica/resync.rs	self\.outbox = self\.pending\.iter()\.map(|p| p\.out\.clone())\.collect();	self.outbox.clear();	a resync does not queue the pending ops to be sent again
app-key	crates/app/meldframe-app/src/app/frames.rs	\.on_event_keyed(seq, actor, key, command)	.on_event_keyed(seq, actor, None, command)	the app ignores the key an event frame carries and compares actor and command
app-reload-applied	crates/app/meldframe-app/src/app/link.rs	self\.replica\.resync_doc(doc, seq, applied)	self.replica.resync_doc(doc, seq, \&[])	a reload replays ops the snapshot already holds
app-reload-subscribe	crates/app/meldframe-app/src/app/link.rs	self\.start(now_ms, fx);	let _ = now_ms;	a reload does not go to connecting and subscribe from the snapshot
app-reload-halted	crates/app/meldframe-app/src/app/machine.rs	!ui \&\& !reload {	!ui {	a halted app ignores a reload like any other action
app-room	crates/app/meldframe-app/src/document/commands.rs	if r\.pending_len() + cmds\.len() > max {	if false {	a list action that does not fit the queue is applied in part
own-by-key	crates/core/meldframe-history/src/sync/replica.rs	Some(k) => self\.pending\.iter()\.position(|p| p\.out\.key == k),	Some(_) => (self.pending.front().map(|p| \&p.json) == Some(\&cmd_json(cmd))).then_some(0),	an event of my actor is taken for the ack of my oldest pending op by actor and command, not by key
own-keyless	crates/core/meldframe-history/src/sync/replica.rs	None => (self\.pending\.front()\.map(|p| \&p\.json) == Some(\&cmd_json(cmd)))\.then_some(0),	None => None,	an event without a key (an old log) is never recognised as mine
own-out-of-order	crates/core/meldframe-history/src/sync/replica.rs	Some(k) => self\.pending\.iter()\.position(|p| p\.out\.key == k),	Some(k) => self.pending.front().filter(|p| p.out.key == k).map(|_| 0),	an op of mine that the server ordered ahead of an older one is not confirmed by its key
own-diverged	crates/core/meldframe-history/src/sync/replica.rs	if self\.pending\[i\]\.json != cmd_json(cmd) {	if false {	a key of my pending op that comes back with another command is taken for my op
own-actor-guard	crates/core/meldframe-history/src/sync/replica.rs	if let Some(i) = at\.filter(|_| actor == self\.actor) {	if let Some(i) = at {	another actor that uses the key of my pending op is taken for me
ooo-settle	crates/core/meldframe-history/src/sync/replica/confirm.rs	self\.settle(i);	self.pending.remove(i);	an op confirmed by its event keeps its history step pending
ack-guard	crates/core/meldframe-history/src/sync/replica/confirm.rs	if seq > self\.seq {	if false {	an answer that runs ahead of the stream drains an op whose event is still to come
resync-behind	crates/core/meldframe-history/src/sync/replica/resync.rs	if seq < self\.seq {	if false {	a snapshot older than the replica is accepted
resync-kind	crates/core/meldframe-history/src/sync/replica/resync.rs	if p\.out\.kind != OpKind::Edit {	if false {	a replayed undo or redo op is not kept as an op that sets its value (the replica then corrects it)
resync-optimistic	crates/core/meldframe-history/src/sync/replica/resync.rs	view\.set_optimistic(true);	view.set_optimistic(false);	the view after a resync is not optimistic
resync-ideal	crates/core/meldframe-history/src/sync/replica/resync.rs	self\.drop_ideal();	{}	a resync keeps the confirmed state a stale undo was worked out against
undo-empty	crates/core/meldframe-history/src/sync/replica.rs	if !self\.view\.can_undo() {	if false {	undo at the cap with nothing to undo is an error, not false
redo-empty	crates/core/meldframe-history/src/sync/replica.rs	if !self\.view\.can_redo() {	if false {	redo at the cap with nothing to redo is an error, not false
app-acked	crates/app/meldframe-app/src/app/frames.rs	if let Some(dropped) = self\.replica\.on_ack(&key, seq) {	if let Some(dropped) = None::<usize> {	the app ignores the answer to a repeated send, so an op the snapshot holds stays pending
app-dropped	crates/app/meldframe-app/src/app/frames.rs	if count > 0 {	if false {	a reload that drops ops says nothing
app-refused-code	crates/app/meldframe-app/src/app/link.rs	code: e\.code()\.to_string(),	code: String::new(),	a refused reload does not say why
rename-stale-var	crates/core/meldframe-history/src/undo/remote_vars.rs	if !variable_replaced(r, &id) {	if true {	my rename of a variable stays after another actor renamed, removed or made it again, so undo overwrites theirs
rename-stale-col	crates/core/meldframe-history/src/undo/remote_vars.rs	if !collection_replaced(r, &id) {	if true {	my rename of a collection stays after another actor renamed, removed or made it again
rename-stale-mode	crates/core/meldframe-history/src/undo/remote_vars.rs	if !mode_replaced(r, &collection, &mode) {	if true {	my rename of a mode stays after another actor renamed or removed the mode, or removed its collection
rename-remote-removed	crates/core/meldframe-history/src/undo/remote_vars.rs	Command::RenameVariable { id: rid, .. } | Command::RemoveVariable { id: rid } => rid == id,	Command::RenameVariable { id: rid, .. } => rid == id,	my rename of a variable stays after another actor removed the variable
rename-snapshot-var	crates/core/meldframe-history/src/undo/remote_vars.rs	variable\.name = name\.clone();	let _ = name;	the variable my undo adds again takes no rename of another actor
rename-snapshot-col	crates/core/meldframe-history/src/undo/remote_vars.rs	collection\.name = name\.clone();	let _ = name;	the collection my undo adds again takes no rename of another actor
rename-snapshot-mode	crates/core/meldframe-history/src/undo/remote_vars.rs	mode\.name = name\.clone();	let _ = name;	the mode my undo adds again takes no rename of another actor
rename-inverse-var	crates/core/meldframe-variables/src/apply.rs	name: v\.name\.clone(),	name: format!("{}-x", v.name),	the inverse of a variable rename is not the rename back
rename-inverse-mode	crates/core/meldframe-variables/src/apply.rs	name: m\.name\.clone(),	name: format!("{}-x", m.name),	the inverse of a mode rename is not the rename back
rename-dup-name	crates/core/meldframe-variables/src/check.rs	.any(|o| o\.id != \*id && o\.collection == v\.collection && o\.name == \*name)	.any(|_| false)	a rename to a name another variable of the collection holds is accepted (the last writer does not check)
rename-dup-self	crates/core/meldframe-variables/src/check.rs	.any(|o| o\.id != \*id && o\.collection	.any(|o| o.collection	a rename to the name the variable already has is refused as a duplicate
rename-footprint	crates/core/meldframe-variables/src/footprint.rs	Command::RenameVariable { id, .. } => field(var(id), vec!\[NAME\.into()\]),	Command::RenameVariable { id, .. } => (vec![], vec![]),	an undo does not depend on the pending rename it reverses
rename-touched	crates/core/meldframe-variables/src/apply.rs	Command::RenameCollection { id, .. } => vec!\[col(id)\],	Command::RenameCollection { id, .. } => vec![],	ifSeq does not guard a collection against a rename
rename-revert	crates/core/meldframe-history/src/revert/batch.rs	| Command::RenameVariable { id, .. }	| Command::RenameCollection { id, .. }	a revert does not list a rename of a variable as not taken back
rename-inverse-col	crates/core/meldframe-variables/src/apply.rs	name: c\.name\.clone(),	name: format!("{}-x", c.name),	the inverse of a collection rename is not the rename back
rename-addmode-name	crates/core/meldframe-variables/src/footprint.rs	, mode_name(&mode\.id)\],	],	an undo that adds a mode again does not depend on the pending rename that named it
rename-mode-exists	crates/core/meldframe-variables/src/footprint.rs	r\.push(pair(col(collection), mode));	let _ = mode;	an undo of a mode rename does not depend on the pending op that added the mode
rename-mode-write	crates/core/meldframe-variables/src/footprint.rs	vec!\[mode_name(mode)\]	vec![]	a mode rename writes no name, so an undo does not depend on the pending rename it reverses
rename-readd-var	crates/core/meldframe-history/src/undo/remote_vars.rs	^        Command::AddVariable { variable } => variable\.id == id,	        Command::AddVariable { .. } => false,	my rename of a variable stays after another actor made a variable of that id again
rename-readd-col	crates/core/meldframe-history/src/undo/remote_vars.rs	Command::AddCollection { collection: c } => c\.id == collection,	Command::AddCollection { .. } => false,	my rename of a mode stays after another actor made its collection again
rename-readd-mode	crates/core/meldframe-history/src/undo/remote_vars.rs	} => rc == collection && rm\.id == mode,	} => false,	my rename of a mode stays after another actor made a mode of that id again
TABLE
MUTATIONS=${MUTATIONS%$'\n'}

if [ "${1:-}" = "--list" ]; then
  cut -f1 <<<"$MUTATIONS"
  exit 0
fi

want=("$@")
current=""
trap '[ -n "$current" ] && { rm -f "$current.mutation"; git checkout -- "$current"; }' EXIT
killed=0; survived=0
crates=(-p meldframe-history -p meldframe-app -p meldframe-variables-rename-tests)
# The app sessions against the real in-memory server are test files of the server (apps/server/tests), named one by one so
# that a mutant does not run the whole server suite.
server_tests=(-p meldframe-server --test app_connection --test app_gesture_session --test app_reload --test app_reload_halted
  --test app_restart --test app_robust --test app_session --test app_session_faults --test activity_healing
  --test activity_two_editors_and_an_agent --test activity_wire)
# Both groups of tests; the server's run only when the first group passed, unless every failure is wanted.
run_tests() {
  cargo test "${crates[@]}" "$@"
  local first=$?
  if [ $first -ne 0 ] && [[ " $* " != *" --no-fail-fast "* ]]; then return $first; fi
  cargo test "${server_tests[@]}" "$@"
  local second=$?
  [ $first -ne 0 ] && return $first
  return $second
}
while IFS=$'\t' read -r name file from to what; do
  if [ ${#want[@]} -gt 0 ] && [[ ! " ${want[*]} " == *" $name "* ]]; then continue; fi
  if ! git diff --quiet -- "$file"; then echo "FAIL: $file has local changes; commit or stash them first"; exit 2; fi
  current=$file
  # No `sed -i`: BSD sed (macOS) takes the next word as the backup suffix. The file is written back by hand (`cat >` keeps its
  # mode and inode); git restores it later, and the trap removes the scratch copy.
  if ! sed "s#$from#$to#" "$file" > "$file.mutation"; then
    rm -f "$file.mutation"
    echo "FAIL: $name: sed failed on $file"; exit 2
  fi
  if ! cat "$file.mutation" > "$file"; then
    rm -f "$file.mutation"
    echo "FAIL: $name: could not write $file"; exit 2
  fi
  rm -f "$file.mutation"
  if git diff --quiet -- "$file"; then echo "FAIL: $name: the pattern was not found in $file"; exit 2; fi
  # A mutant that does not compile, or a cargo failure unrelated to it, is not a kill: build first.
  if ! run_tests --no-run >"$LOGS/mutation-$name.build.log" 2>&1; then
    git checkout -- "$file"
    current=""
    echo "BROKEN:   $name does not build (see $LOGS/mutation-$name.build.log)"
    exit 2
  fi
  MELDFRAME_SEEDS=${MELDFRAME_MUTATION_SEEDS:-100} run_tests >"$LOGS/mutation-$name.log" 2>&1
  status=$?
  # The full pass runs when the quick pass found nothing, and also when it stopped without a failing test (a test
  # binary that crashed hides the binaries after it), so BROKEN is only decided on the full suite.
  if [ $status -eq 0 ] || ! grep -qE '^test [A-Za-z0-9_:]+ \.\.\. FAILED$' "$LOGS/mutation-$name.log"; then
    run_tests --no-fail-fast >"$LOGS/mutation-$name.log" 2>&1
    status=$?
  fi
  git checkout -- "$file"
  current=""
  # Killed means at least one test really failed, not just a non-zero exit.
  if [ $status -ne 0 ] && grep -qE '^test [A-Za-z0-9_:]+ \.\.\. FAILED$' "$LOGS/mutation-$name.log"; then
    killed=$((killed + 1))
    echo "killed:   $name ($what)"
    grep -E '^test [A-Za-z0-9_:]+ \.\.\. FAILED$' "$LOGS/mutation-$name.log" | sed 's/^test /            /; s/ \.\.\. FAILED//' | head -3
  elif [ $status -ne 0 ]; then
    echo "BROKEN:   $name: the tests failed without a failing test (see $LOGS/mutation-$name.log)"
    exit 2
  else
    survived=$((survived + 1))
    echo "SURVIVED: $name ($what)"
  fi
done <<<"$MUTATIONS"
echo "mutation check: $killed killed, $survived survived"
[ $survived -eq 0 ]
