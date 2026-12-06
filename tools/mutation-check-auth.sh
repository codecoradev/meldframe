#!/usr/bin/env bash
# Mutation check for the auth rules (ADR-0022, slice 20): switch one rule of the auth code off in the source, run the
# tests that own that rule and demand that at least one fails, then restore the file. A mutant that survives is reported
# and fails the run, unless it is listed in EQUIVALENT below with the reason it cannot be told from the original.
#
#   tools/mutation-check-auth.sh             run every mutation
#   tools/mutation-check-auth.sh NAME ...    run the named ones
#   tools/mutation-check-auth.sh --list      print the names
#   tools/mutation-check-auth.sh --validate  text only, no cargo: every row has six fields, the names are unique, every
#                                            file exists and every pattern matches exactly one line of its file
#
# Each mutant runs in two passes. The quick pass runs only the test binaries named in the row (cargo arguments, an exact
# `--test` binary or `--lib` for each rule), and the property tests with MELDFRAME_MUTATION_SEEDS seeds (50 by default);
# most mutants die there in seconds. A mutant that survives it gets the full pass: every test of the crate of the file
# and of every crate the row names, `--no-fail-fast`, with MELDFRAME_SEEDS if it is set. A mutant is only reported as
# surviving when the whole suite of those crates misses it. The working tree must be clean in the files a mutation
# touches; they are restored with `git checkout`.
#
# WARNING: this script edits source files in the working tree, one mutant at a time. Run it in a throwaway worktree
# (`git worktree add --detach ../mutation-check-auth`, with its own CARGO_TARGET_DIR), never in a checkout that holds
# uncommitted work. It refuses to mutate a file that has local changes and restores the file on exit (a trap), but a run
# that is killed (SIGKILL, a power cut) skips the trap and can leave a mutated file and a `<file>.mutation` scratch copy
# behind: run `git status`, put the file back with `git checkout -- <file>` and delete the `*.mutation` file.
#
# Do not run the full list on a laptop (`--list | wc -l` counts it): each mutant rebuilds one auth crate and its
# dependents' test binaries. Use it with a few names for work on the auth rules
# (`tools/mutation-check-auth.sh NAME ...`). The full list runs in the `mutation-check-auth` job of the nightly workflow:
# read that result, or start it with `gh workflow run nightly.yml --ref develop`.
#
# A mutant that does not build, or whose tests fail without a failing test, is BROKEN and stops the run with exit 2;
# MELDFRAME_MUTATION_KEEP_GOING=1 goes on to the next one and still exits non-zero at the end (to repair a table in one run).
#
# Every mutation is one line of tab-separated fields (none may be empty: `read` folds empty fields away): name, file,
# sed pattern (# is the delimiter, so it must not appear; basic regular expressions, so a dot, a star and a bracket are
# escaped and an ampersand in the replacement is written \&), replacement, the cargo arguments of the quick pass, and what
# it switches off.
set -uo pipefail
cd "$(dirname "$0")/.."
export CARGO_INCREMENTAL=0
LOGS=${TMPDIR:-/tmp}  # where the logs of a mutant go

# The tables are read with `read -d ''`, not `$(cat <<...)`: bash 3.2 (the one macOS ships) looks for the closing parenthesis
# inside a here-document in `$( )` even when the delimiter is quoted, and this table has unbalanced parentheses and quotes.
IFS= read -r -d '' MUTATIONS <<'TABLE' || true
auth-idle-limit	crates/core/meldframe-auth/src/session.rs	&& now\.saturating_sub(last_seen) < self\.idle_ms	\&\& true	-p meldframe-auth --test limits --test session	a session that has been unused for the idle limit is still alive
auth-absolute-limit	crates/core/meldframe-auth/src/session.rs	&& now\.saturating_sub(created) < self\.absolute_ms	\&\& true	-p meldframe-auth --test limits --test session	a session that is older than the absolute limit is still alive, whatever its use
auth-idle-edge	crates/core/meldframe-auth/src/session.rs	saturating_sub(last_seen) < self\.idle_ms	saturating_sub(last_seen) <= self.idle_ms	-p meldframe-auth --test limits	the idle limit is reached one millisecond late
auth-absolute-edge	crates/core/meldframe-auth/src/session.rs	saturating_sub(created) < self\.absolute_ms	saturating_sub(created) <= self.absolute_ms	-p meldframe-auth --test limits	the absolute limit is reached one millisecond late
auth-skew-created	crates/core/meldframe-auth/src/session.rs	created <= ahead$	true	-p meldframe-auth --test limits	a session that began far ahead of the clock is alive
auth-skew-last-seen	crates/core/meldframe-auth/src/session.rs	&& last_seen <= ahead	\&\& true	-p meldframe-auth --test limits	a last use far ahead of the clock keeps a session alive for ever
auth-skew-width	crates/core/meldframe-auth/src/session.rs	pub const SKEW_MS: u64 = 60_000;	pub const SKEW_MS: u64 = 3_600_000;	-p meldframe-auth --test limits	the leeway for the clocks of two machines is an hour
auth-revoke-index	crates/core/meldframe-auth/src/sessions.rs	^        index\.remove(session);$	        let _ = \&index;	-p meldframe-auth --test session	a revoked session stays in the index and is found again
auth-revoke-bus	crates/core/meldframe-auth/src/sessions.rs	self\.bus\.publish(session\.clone());	let _ = session;	-p meldframe-auth --test session	a revoked session is not announced on the bus its sockets read
auth-is-current-absent	crates/core/meldframe-auth/src/sessions.rs	^            Seen::Live(\.\.)$	            Seen::Live(..) | Seen::Absent	-p meldframe-auth --test session	a session that is not in the index is current
auth-is-current-clock	crates/core/meldframe-auth/src/sessions.rs	(self\.clock)(), false, false	0, false, false	-p meldframe-auth --test session	is_current judges the limits at the epoch, not at the clock
auth-active-touch	crates/core/meldframe-auth/src/sessions.rs	self\.lookup\.touch(session, now);	let _ = (session, now);	-p meldframe-auth --test session	a frame of the client does not write the use of its session
auth-touch-resolve	crates/core/meldframe-auth/src/sessions.rs	self\.lookup\.touch(&session, now);	let _ = (\&session, now);	-p meldframe-auth --test session	a request does not write the use of its session
auth-touch-throttle	crates/core/meldframe-auth/src/sessions.rs	>= TOUCH_EVERY_MS;	>= 0;	-p meldframe-auth --test session	the store is written at every request, not once a minute
auth-use-restarts-idle	crates/core/meldframe-auth/src/sessions.rs	= self\.last_seen_ms\.max(now);	= self.last_seen_ms;	-p meldframe-auth --test session	the use of a session does not restart its idle limit
auth-over-limit-ended	crates/core/meldframe-auth/src/sessions.rs	^        if !self\.limits\.live(now, e\.created_ms, e\.last_seen_ms) {$	        if false {	-p meldframe-auth --test session	a session over its limits is still let in from the index
auth-record-limits	crates/core/meldframe-auth/src/sessions.rs	\.live(now, record\.created_ms, record\.last_seen_ms)	.live(now, now, now)	-p meldframe-auth --test session	a record from the store that is over its limits is admitted
auth-sound-person	crates/core/meldframe-auth/src/sessions.rs	\.is_some_and(|id| !id\.is_empty());	.is_some_and(|_| true);	-p meldframe-auth --test session	an actor with no person id is a person
auth-sound-workspace	crates/core/meldframe-auth/src/sessions.rs	&& meldframe_text::workspace_name(workspace)\.is_ok()	\&\& true	-p meldframe-auth --test session	a record with an unsound workspace name is a person's session
auth-admit-revoked	crates/core/meldframe-auth/src/sessions.rs	Revoked::Yes => return Err(AuthError::Unauthenticated),	Revoked::Yes => {}	-p meldframe-auth --test session	a session revoked while the store was asked is admitted
auth-admit-unknown	crates/core/meldframe-auth/src/sessions.rs	Revoked::Unknown => {$	Revoked::Unknown => if false {	-p meldframe-auth --test session	an admission that cannot tell whether a revocation was missed goes on
auth-index-cap	crates/core/meldframe-auth/src/sessions.rs	if index\.len() >= MAX_INDEXED {	if false {	-p meldframe-auth --test session	the index of sessions has no cap
auth-cookie-only	crates/core/meldframe-auth/src/sessions.rs	match credential\.as_cookie() {	match credential.as_cookie().or(credential.as_bearer()) {	-p meldframe-auth --test session	a bearer token is read as a session cookie
auth-person-kind	crates/core/meldframe-auth/src/sessions.rs	Principal::__mint_person(e\.workspace\.as_str(), e\.actor\.as_str());	Principal::agent(e.workspace.as_str(), e.actor.as_str(), meldframe_principal::Tiers::all());	-p meldframe-auth --test session	a signed-in person is not a person
auth-client-web	crates/core/meldframe-auth/src/sessions.rs	person\.with_client_kind(ClientKind::Web)	person.with_client_kind(ClientKind::Agent)	-p meldframe-auth --test session	a session is an agent client
auth-bus-yes	crates/core/meldframe-auth/src/bus.rs	if recent\.iter()\.any(|(e, s)| \*e > seen && s == session) {	if false {	-p meldframe-auth --test session	the bus never says a session was revoked
auth-bus-unknown	crates/core/meldframe-auth/src/bus.rs	if \*oldest <= seen\.saturating_add(1)	if true	-p meldframe-auth --test session	the bus guesses No when its window no longer covers the epoch
auth-bus-trim	crates/core/meldframe-auth/src/bus.rs	while recent\.len() > Self::WINDOW {	while false {	-p meldframe-auth --test session	the window of the bus is not bounded
auth-bus-epoch	crates/core/meldframe-auth/src/bus.rs	load(Ordering::Relaxed) + 1;	load(Ordering::Relaxed) + 0;	-p meldframe-auth --test session	a revocation does not move the epoch the sockets read
auth-denial-revoked	crates/core/meldframe-auth/src/identity.rs	Denial::GrantRevoked => "grant_revoked",	Denial::GrantRevoked => "grant_pending",	-p meldframe-auth --test denial	a revoked grant answers with the code of a pending one
auth-denial-limit	crates/core/meldframe-auth/src/identity.rs	Denial::GrantLimit => "grant_limit",	Denial::GrantLimit => "grant_revoked",	-p meldframe-auth --test denial	a grant over the cap answers with the code of a revoked one
auth-origin-exact	crates/core/meldframe-auth/src/origin.rs	(Some(one), None) => one == public\.text\.as_bytes(),	(Some(_), None) => true,	-p meldframe-auth --test origin	any Origin header is the public origin
auth-origin-repeated	crates/core/meldframe-auth/src/origin.rs	(Some(_), Some(_)) => false,	(Some(_), Some(_)) => true,	-p meldframe-auth --test origin	a repeated Origin header is let in
auth-origin-fetch-site	crates/core/meldframe-auth/src/origin.rs	Some(b"same-origin"), None)	Some(b"same-origin"), _)	-p meldframe-auth --test origin	a repeated Sec-Fetch-Site header is let in
auth-origin-upgrade	crates/core/meldframe-auth/src/origin.rs	upgrade || !matches!	false || !matches!	-p meldframe-auth --test origin	a WebSocket upgrade by GET is not held to the Origin rule
auth-cookie-repeated	crates/core/meldframe-auth/src/cookie.rs	if key == name && found\.replace(value)\.is_some() {	if key == name \&\& found.replace(value).is_some() \&\& false {	-p meldframe-auth --test cookie	the session cookie sent twice is read as one
auth-cookie-bytes	crates/core/meldframe-auth/src/cookie.rs	if bytes > MAX_COOKIE_BYTES {	if false {	-p meldframe-auth --test cookie	a cookie header of any size is read
auth-cookie-value	crates/core/meldframe-auth/src/cookie.rs	v\.is_empty() || v\.len() > MAX_COOKIE_VALUE || 	false || 	-p meldframe-auth --test cookie	an empty or oversize session cookie value is a credential
principal-unreadable	crates/core/meldframe-principal/src/lib.rs	let Some(base) = registry else {	let Some(base) = registry.or(Some(Policy::Auto)) else {	-p meldframe-principal --test policy	a policy that cannot be read is Auto
principal-cap	crates/core/meldframe-principal/src/lib.rs	if !self\.may(tier) {	if false {	-p meldframe-principal --test policy	a tier outside the credential's cap is not denied
principal-person-ask	crates/core/meldframe-principal/src/lib.rs	(Kind::Person, Policy::Ask) => Policy::Auto,	(Kind::Person, Policy::Ask) => Policy::Ask,	-p meldframe-principal --test policy	a person is asked about their own call
principal-person-deny	crates/core/meldframe-principal/src/lib.rs	(Kind::Person, Policy::Ask) => Policy::Auto,	(Kind::Person, _) => Policy::Auto,	-p meldframe-principal --test policy	a person's Deny becomes Auto
principal-agent-ask	crates/core/meldframe-principal/src/lib.rs	(_, base) => base,	(_, _) => Policy::Auto,	-p meldframe-principal --test policy	an agent's Ask and Deny become Auto
principal-as-person	crates/core/meldframe-principal/src/lib.rs	(self\.kind == Kind::Person)\.then_some(	(self.kind == Kind::Agent).then_some(	-p meldframe-principal --test principal	an agent is a person for the gate that only a person passes
principal-new-fails-closed	crates/core/meldframe-principal/src/lib.rs	Self::agent(workspace, actor, Tiers::all())	Self::build(workspace.into(), actor.into(), Kind::Person, Tiers::all())	-p meldframe-principal --test principal	a principal nobody marked is a person
principal-mint-tiers	crates/core/meldframe-principal/src/lib.rs	Kind::Person, Tiers::all())	Kind::Person, Tiers::none())	-p meldframe-principal --test principal --test policy	a person reaches no tier
principal-tiers-of	crates/core/meldframe-principal/src/lib.rs	mask | Self::bit(\*t)	mask \& Self::bit(*t)	-p meldframe-principal --test principal --test policy	a cap built from a list of tiers holds none of them
principal-grant-id-kind	crates/core/meldframe-principal/src/lib.rs	if self\.kind != Kind::Agent {	if false {	-p meldframe-principal --test principal	a person has the grant id of an agent actor
principal-default-client	crates/core/meldframe-principal/src/lib.rs	client: ClientKind::Agent,	client: ClientKind::Web,	-p meldframe-principal --test principal	a principal nobody marked is a web client
oidc-alg	crates/core/meldframe-oidc/src/header.rs	if header\.get("alg")\.and_then(Value::as_str) != Some("RS256") {	if false {	-p meldframe-oidc --test header	a token signed with any algorithm is read (alg none, HS256)
oidc-forbidden-header	crates/core/meldframe-oidc/src/header.rs	if FORBIDDEN\.iter()\.any(|name| header\.contains_key(\*name)) {	if false {	-p meldframe-oidc --test header	a header that names its own key (jku, jwk, x5u, x5c, crit) is read
oidc-forbidden-jku	crates/core/meldframe-oidc/src/header.rs	\["jku", "jwk"	["jwk", "jwk"	-p meldframe-oidc --test header	a header with a jku is read
oidc-typ-required	crates/core/meldframe-oidc/src/header.rs	None if typ_required =>	None if false =>	-p meldframe-oidc --test header --test logout_token	a logout token with no typ is read
oidc-typ-match	crates/core/meldframe-oidc/src/header.rs	Some(t) if !t\.as_str()\.is_some_and(|t| typ\.contains(&t)) => {	Some(_) if false => {	-p meldframe-oidc --test header	a token of the wrong typ is read
oidc-kid-empty	crates/core/meldframe-oidc/src/header.rs	Some(kid) if !kid\.is_empty() && kid\.len() <= MAX_KID	Some(kid) if kid.len() <= MAX_KID	-p meldframe-oidc --test header	an empty kid is looked up
oidc-signature	crates/core/meldframe-oidc/src/verify.rs	if !key\.verify(signed\.as_bytes(), &decode(sig)?) {	if false {	-p meldframe-oidc --test header --test signed_scan --test claims	a token with a wrong signature is accepted
oidc-signed-range	crates/core/meldframe-oidc/src/verify.rs	&token\[\.\.head\.len() + 1 + body\.len()\]	\&token[..head.len()]	-p meldframe-oidc --test claims --test signed_scan	the signature covers the header and not the payload
oidc-token-length	crates/core/meldframe-oidc/src/verify.rs	if token\.len() > accept\.max_len {	if false {	-p meldframe-oidc --test header --test claims	a token of any length is read
oidc-three-parts	crates/core/meldframe-oidc/src/verify.rs	let (Some(head), Some(body), Some(sig), None) =	let (Some(head), Some(body), Some(sig), _) =	-p meldframe-oidc --test header	a token with a fourth part is read
oidc-ascii	crates/core/meldframe-oidc/src/verify.rs	if !token\.is_ascii() || 	if false || 	-p meldframe-oidc --test header	a token with a non-ASCII character is read
oidc-key-refused	crates/core/meldframe-oidc/src/verify.rs	Lookup::Refused => return Err(VerifyError::KeyRefused),	Lookup::Refused => return Err(VerifyError::UnknownKid),	-p meldframe-oidc --test jwks --test claims	a key the set refused is reported as unknown
oidc-issuer	crates/core/meldframe-oidc/src/claims.rs	if all\.get("iss")\.and_then(Value::as_str) != Some(expect\.issuer) {	if false {	-p meldframe-oidc --test claims	a token of another issuer is accepted
oidc-audience	crates/core/meldframe-oidc/src/claims.rs	if !audience\.iter()\.any(|a| a == expect\.audience) {	if false {	-p meldframe-oidc --test claims	a token for another audience is accepted
oidc-expired	crates/core/meldframe-oidc/src/claims.rs	if expires_at + LEEWAY_SECS <= expect\.now {	if false {	-p meldframe-oidc --test claims --test claims_time	an expired token is accepted
oidc-expired-edge	crates/core/meldframe-oidc/src/claims.rs	if expires_at + LEEWAY_SECS <= expect\.now {	if expires_at + LEEWAY_SECS < expect.now {	-p meldframe-oidc --test claims_time	a token is accepted at the instant its leeway ends
oidc-iat-future	crates/core/meldframe-oidc/src/claims.rs	if issued_at > latest_ahead {	if false {	-p meldframe-oidc --test claims --test claims_time	a token issued in the future is accepted
oidc-nbf	crates/core/meldframe-oidc/src/claims.rs	if not_before\.is_some_and(|nbf| nbf > latest_ahead) {	if false {	-p meldframe-oidc --test claims --test claims_time	a token that is not yet valid is accepted
oidc-lifetime	crates/core/meldframe-oidc/src/claims.rs	if expires_at - issued_at > expect\.max_lifetime {	if false {	-p meldframe-oidc --test claims --test claims_time	a token with a lifetime over the cap is accepted
oidc-lifetime-cap-lowers	crates/core/meldframe-oidc/src/claims.rs	self\.max_lifetime\.min(secs)	self.max_lifetime.max(secs)	-p meldframe-oidc --test claims --test access_token	a caller can raise the lifetime cap above the rule's
oidc-exp-before-iat	crates/core/meldframe-oidc/src/claims.rs	if expires_at <= issued_at {	if expires_at < issued_at {	-p meldframe-oidc --test claims_time	a token that expires the instant it is issued is accepted
oidc-subject-length	crates/core/meldframe-oidc/src/claims.rs	|s| s\.len() > MAX_SUBJECT	|_| false	-p meldframe-oidc --test claims	a subject of any length is accepted
oidc-id-events	crates/core/meldframe-oidc/src/id_token.rs	if claims\.get("events")\.is_some() {	if false {	-p meldframe-oidc --test id_token	a logout token is accepted as an ID token
oidc-id-nonce-missing	crates/core/meldframe-oidc/src/id_token.rs	None => return Err(IdTokenError::NonceMissing),	None => {}	-p meldframe-oidc --test id_token	an ID token with no nonce is accepted
oidc-id-nonce-mismatch	crates/core/meldframe-oidc/src/id_token.rs	if !bool::from(nonce\.as_bytes()\.ct_eq(attempt\.nonce()\.as_bytes())) {	if false {	-p meldframe-oidc --test id_token	an ID token with the nonce of another attempt is accepted
oidc-id-nonce-type	crates/core/meldframe-oidc/src/id_token.rs	Some(_) => return Err(IdTokenError::NonceInvalid),	Some(_) => {}	-p meldframe-oidc --test id_token	an ID token whose nonce is not text is accepted
oidc-id-azp-missing	crates/core/meldframe-oidc/src/id_token.rs	None if claims\.audience()\.len() > 1 =>	None if false =>	-p meldframe-oidc --test id_token	an ID token for several audiences with no azp is accepted
oidc-id-azp-mismatch	crates/core/meldframe-oidc/src/id_token.rs	Some(azp) if azp\.as_str() != Some(rules\.client_id) => {	Some(_) if false => {	-p meldframe-oidc --test id_token	an ID token authorized for another party is accepted
oidc-id-subject	crates/core/meldframe-oidc/src/id_token.rs	Some(sub) if !sub\.is_empty() => sub\.to_owned(),	Some(sub) => sub.to_owned(),	-p meldframe-oidc --test id_token	an ID token with an empty subject is accepted
oidc-id-before-attempt	crates/core/meldframe-oidc/src/id_token.rs	if claims\.issued_at()\.saturating_add(LEEWAY_SECS) < attempt\.created_at() {	if false {	-p meldframe-oidc --test id_token --test id_token_order	an ID token issued before the attempt began is accepted
oidc-state	crates/core/meldframe-oidc/src/login.rs	if !bool::from(state\.ct_eq(self\.state\.as_bytes())) {	if false {	-p meldframe-oidc --test login	a callback with another state is accepted
oidc-callback-issuer	crates/core/meldframe-oidc/src/login.rs	\.is_some_and(|iss| issuer\.is_empty() || iss != issuer)	.is_some_and(|_| false)	-p meldframe-oidc --test login	a callback from another issuer is accepted (RFC 9207)
oidc-attempt-expiry	crates/core/meldframe-oidc/src/login.rs	now\.saturating_sub(self\.created_at) >= ATTEMPT_LIFETIME_SECS	false	-p meldframe-oidc --test login	a sign-in attempt never runs out
oidc-attempt-future	crates/core/meldframe-oidc/src/login.rs	let from_the_future = self\.created_at > now\.saturating_add(LEEWAY_SECS);	let from_the_future = false;	-p meldframe-oidc --test login	an attempt that began in the future is accepted
oidc-entropy-stuck	crates/core/meldframe-oidc/src/login.rs	let stuck = chunks\.iter()\.any(|c| c\.iter()\.all(|b| \*b == c\[0\]));	let stuck = false;	-p meldframe-oidc --test login	an attempt is begun from entropy that is one byte repeated
oidc-entropy-twice	crates/core/meldframe-oidc/src/login.rs	let twice = state == nonce || state == verifier || nonce == verifier;	let twice = false;	-p meldframe-oidc --test login	an attempt reuses one secret for state, nonce and verifier
oidc-replayed	crates/core/meldframe-oidc/src/replay.rs	if let Some(entry) = self\.kept\.get_mut(jti) {	if let Some(entry) = self.kept.get_mut(jti).filter(|_| false) {	-p meldframe-oidc --test replay --lib	a logout token is accepted a second time
oidc-replay-full	crates/core/meldframe-oidc/src/replay.rs	if self\.kept\.len() >= self\.capacity {	if false {	-p meldframe-oidc --test replay --lib	the replay set has no capacity
oidc-replay-expired	crates/core/meldframe-oidc/src/replay.rs	if until <= now {	if false {	-p meldframe-oidc --test replay --lib	an expired logout token is remembered and accepted
oidc-replay-too-far	crates/core/meldframe-oidc/src/replay.rs	if until > now\.saturating_add(MAX_REPLAY_KEEP_SECS) {	if false {	-p meldframe-oidc --test replay --lib	a logout token that expires far ahead fills the set for ever
oidc-replay-forget	crates/core/meldframe-oidc/src/replay.rs	self\.kept\.retain(|_, entry| entry\.until > now);	let _ = now;	-p meldframe-oidc --test replay --lib	the replay set never forgets a token that expired
oidc-logout-audience	crates/core/meldframe-oidc/src/logout.rs	if claims\.audience()\.len() != 1 {	if false {	-p meldframe-oidc --test logout_token	a logout token for several audiences is accepted
oidc-logout-events	crates/core/meldframe-oidc/src/logout.rs	None => return Err(LogoutError::EventsMissing),	None => {}	-p meldframe-oidc --test logout_token	a logout token with no events claim is accepted
oidc-logout-event-exact	crates/core/meldframe-oidc/src/logout.rs	members\.len() == 1	true	-p meldframe-oidc --test logout_token	a logout token with other events beside the logout event is accepted
oidc-logout-nonce	crates/core/meldframe-oidc/src/logout.rs	if claims\.get("nonce")\.is_some() {	if false {	-p meldframe-oidc --test logout_token	an ID token with a nonce is accepted as a logout token
oidc-logout-who	crates/core/meldframe-oidc/src/logout.rs	if subject\.is_none() && sid\.is_none() {	if false {	-p meldframe-oidc --test logout_token	a logout token that names neither subject nor session is accepted
oidc-logout-lifetime	crates/core/meldframe-oidc/src/logout.rs	pub const MAX_LOGOUT_LIFETIME_SECS: u64 = 120;	pub const MAX_LOGOUT_LIFETIME_SECS: u64 = 86_400;	-p meldframe-oidc --test logout_token --test replay	a logout token may live a day
oidc-access-wrong-kind	crates/core/meldframe-oidc/src/access.rs	if claims\.get("events")\.is_some() || claims\.get("nonce")\.is_some() {	if false {	-p meldframe-oidc --test access_token	an ID token or a logout token is accepted as an access token
oidc-access-client-mismatch	crates/core/meldframe-oidc/src/access.rs	(Some(a), Some(b)) if a != b => Err(AccessError::ClientMismatch),	(Some(_), Some(_)) if false => Err(AccessError::ClientMismatch),	-p meldframe-oidc --test access_token	an access token whose client_id and azp differ is accepted
oidc-access-tier-missing	crates/core/meldframe-oidc/src/access.rs	if rules\.mode == TierMode::Required && !tiers\.read() {	if false {	-p meldframe-oidc --test access_tiers	a token with no read scope is accepted where scopes are required
oidc-access-scope-widened	crates/core/meldframe-oidc/src/access.rs	TierMode::Required => self\.tiers\.intersect(cap),	TierMode::Required => cap,	-p meldframe-oidc --test access_tiers	the scopes of a token do not narrow the cap of its grant
oidc-scope-too-long	crates/core/meldframe-oidc/src/scope.rs	if text\.len() > MAX_SCOPE_BYTES {	if false {	-p meldframe-oidc --test scope	a scope claim of any length is read
oidc-scope-too-many	crates/core/meldframe-oidc/src/scope.rs	if words\.len() > MAX_SCOPES {	if false {	-p meldframe-oidc --test scope	a scope claim with any number of words is read
oidc-scope-malformed	crates/core/meldframe-oidc/src/scope.rs	if !words\.iter()\.all(word) {	if false {	-p meldframe-oidc --test scope	a scope claim with an empty or unprintable word is read
oidc-tier-intersect	crates/core/meldframe-oidc/src/scope.rs	self\.read && other\.read,	self.read || other.read,	-p meldframe-oidc --test access_tiers --test scope	a cap and a scope together reach the read tier of either
oidc-tier-change	crates/core/meldframe-oidc/src/scope.rs	Self::new(has(SCOPE_READ), has(SCOPE_CHANGE), has(SCOPE_DELETE))	Self::new(has(SCOPE_READ), has(SCOPE_READ), has(SCOPE_DELETE))	-p meldframe-oidc --test scope --test access_tiers	the read scope grants the change tier
oidc-jwks-duplicate	crates/core/meldframe-oidc/src/jwks.rs	if keys\.iter()\.any(|(known, _)| known == kid) {	if false {	-p meldframe-oidc --test jwks	a key set with two keys of one kid is read
oidc-jwks-private	crates/core/meldframe-oidc/src/jwks.rs	\.any(|name| member\.contains_key(\*name))	.any(|_| false)	-p meldframe-oidc --test jwks	a key that carries private members is used
oidc-jwks-use	crates/core/meldframe-oidc/src/jwks.rs	|| !is("use", "sig")	|| false	-p meldframe-oidc --test jwks	a key for encryption is used to verify
oidc-jwks-bits	crates/core/meldframe-oidc/src/jwks.rs	if !(MIN_BITS\.\.=MAX_BITS)\.contains(&bits)	if false	-p meldframe-oidc --test jwks	a key of any size is used
oidc-jwks-exponent	crates/core/meldframe-oidc/src/jwks.rs	|| exponent < MIN_EXPONENT	|| false	-p meldframe-oidc --test jwks	a key with a small public exponent is used
oidc-jwks-size	crates/core/meldframe-oidc/src/jwks.rs	if bytes\.len() > MAX_JWKS_BYTES {	if false {	-p meldframe-oidc --test jwks	a key set of any size is read
oidc-jwks-count	crates/core/meldframe-oidc/src/jwks.rs	if list\.len() > MAX_KEYS {	if false {	-p meldframe-oidc --test jwks	a key set with any number of keys is read
identity-held-back	crates/core/meldframe-identity/src/grant_rules.rs	bound\.is_some_and(|b| iat_ms <= b\.saturating_add(LEEWAY_MS))	bound.is_some_and(|_| false)	-p meldframe-identity --test grant_rules --test memory	a token issued before a revoke or an approval still gets in
identity-held-back-edge	crates/core/meldframe-identity/src/grant_rules.rs	iat_ms <= b\.saturating_add(LEEWAY_MS)	iat_ms < b.saturating_add(LEEWAY_MS)	-p meldframe-identity --test grant_rules	a token issued at the instant of the bound still gets in
identity-leeway	crates/core/meldframe-identity/src/grant_rules.rs	pub const LEEWAY_MS: u64 = 60_000;	pub const LEEWAY_MS: u64 = 0;	-p meldframe-identity --test grant_rules --test memory	the leeway for the clocks of two machines is nothing
identity-not-before	crates/core/meldframe-identity/src/grant_rules.rs	\.flat_map(|g| \[g\.confirmed_ms, g\.not_before_ms\])	.flat_map(|g| [g.confirmed_ms, None])	-p meldframe-identity --test grant_rules --test memory	the not_before of a grant does not hold back an older token
identity-live-held-back	crates/core/meldframe-identity/src/grant_rules.rs	^        if held_back(bound, iat_ms) {$	        if false {	-p meldframe-identity --test grant_rules --test memory	a live grant lets in a token issued before it
identity-deny-stays	crates/core/meldframe-identity/src/grant_rules.rs	if newest\.confirmed_ms\.is_some() && !held_back(bound, iat_ms) {	if true {	-p meldframe-identity --test grant_rules --test memory	a denied grant is made again by the next call of the client
identity-one-live-grant	crates/core/meldframe-identity/src/grant_rules.rs	pair\.iter()\.rev()\.find(|g| g\.state\.is_live())	pair.iter().rev().find(|g| g.state == GrantState::Active)	-p meldframe-identity --test grant_rules --test memory	a client with a pending grant gets a second one
identity-person-cap	crates/core/meldframe-identity/src/grant_rules.rs	person_live < crate::MAX_GRANTS_PER_PERSON &&	true \&\&	-p meldframe-identity --test grant_rules --test memory	a person may hold any number of grants
identity-workspace-cap	crates/core/meldframe-identity/src/grant_rules.rs	&& workspace_live < crate::MAX_GRANTS_PER_WORKSPACE	\&\& true	-p meldframe-identity --test grant_rules --test memory	a workspace may hold any number of grants
identity-person-cap-edge	crates/core/meldframe-identity/src/grant_rules.rs	person_live < crate::MAX_GRANTS_PER_PERSON	person_live <= crate::MAX_GRANTS_PER_PERSON	-p meldframe-identity --test grant_rules --test memory	a person may hold one grant more than the cap
identity-approval-now	crates/core/meldframe-identity/src/grant_rules.rs	Some(inherited\.unwrap_or(0)\.max(now_ms)\.max(floor))	Some(inherited.unwrap_or(0).max(floor))	-p meldframe-identity --test grant_rules --test memory	an approval after a revoke does not hold back the tokens of the old grant
identity-allow-again	crates/core/meldframe-identity/src/grant_rules.rs	pair_bound(pair)\.unwrap_or(0)\.max(now_ms)\.max(floor)	pair_bound(pair).unwrap_or(0).max(floor)	-p meldframe-identity --test grant_rules --test memory	allowing a client again does not hold back its old tokens
identity-revoked-floor	crates/core/meldframe-identity/src/grant_rules.rs	\.filter_map(|g| g\.revoked_ms)	.filter_map(|_| None::<u64>)	-p meldframe-identity --test grant_rules --test memory	the time of a revoke does not count in the bound of a new grant
identity-revoke-give-up	crates/core/meldframe-identity/src/grant_rules.rs	(due <= revoked_ms\.saturating_add(REVOKE_GIVE_UP_MS))\.then_some(due)	Some(due)	-p meldframe-identity --test grant_rules --test memory	a revoke at the provider is retried for ever
identity-last-used	crates/core/meldframe-identity/src/grant_rules.rs	now_ms\.saturating_sub(l) >= crate::LAST_USED_EVERY_MS	true	-p meldframe-identity --test grant_rules --test memory	the last use of a grant is written at every call
identity-approve-state	crates/core/meldframe-identity/src/memory/grants.rs	if state != GrantState::Pending {	if false {	-p meldframe-identity --test memory	a grant that is not pending is approved
identity-disabled-person	crates/core/meldframe-identity/src/memory/grants.rs	^        if person\.is_disabled() {$	        if false {	-p meldframe-identity --test memory	a disabled person's agent is let in
identity-revoke-queue	crates/core/meldframe-identity/src/memory/grants.rs	let approved = row\.state == GrantState::Active;	let approved = false;	-p meldframe-identity --test memory	the revoke of an approved grant is not queued at the provider
identity-allow-state	crates/core/meldframe-identity/src/memory/grants.rs	if old\.state != GrantState::Revoked {	if false {	-p meldframe-identity --test memory	a grant that is not revoked is allowed again
identity-session-cap	crates/core/meldframe-identity/src/memory/sessions.rs	\.saturating_sub(MAX_SESSIONS_PER_PERSON);	.saturating_sub(MAX_SESSIONS_PER_PERSON + 1);	-p meldframe-identity --test memory	an eleventh session does not end the oldest
identity-session-cap-ten	crates/core/meldframe-identity/src/session.rs	pub const MAX_SESSIONS_PER_PERSON: usize = 10;	pub const MAX_SESSIONS_PER_PERSON: usize = 11;	-p meldframe-identity --test memory	a person may hold eleven sessions
identity-slot-idle	crates/core/meldframe-identity/src/session.rs	&& now\.saturating_sub(self\.last_seen_ms) < limits\.idle_ms	\&\& true	-p meldframe-identity --test memory	an idle session holds one of the ten slots for ever
identity-live-ended	crates/core/meldframe-identity/src/session.rs	self\.ended\.is_none() && limits\.live(	limits.live(	-p meldframe-identity --test memory	a session that ended is alive
identity-attempt-single-use	crates/core/meldframe-identity/src/memory/seam.rs	Ok(self\.attempts\.remove(name))	Ok(self.attempts.get(name).cloned())	-p meldframe-identity --test memory --test attempt_values	a sign-in attempt can be redeemed twice
identity-attempt-expiry	crates/core/meldframe-identity/src/attempt.rs	&& now\.saturating_sub(created) < ATTEMPT_LIFE_MS	\&\& true	-p meldframe-identity --test memory --test attempt_values	a sign-in attempt never runs out
identity-attempt-skew	crates/core/meldframe-identity/src/attempt.rs	created <= now\.saturating_add(SessionLimits::SKEW_MS)	true	-p meldframe-identity --test memory --test attempt_values	a sign-in attempt from a clock that went back is live for ever
identity-attempts-full	crates/core/meldframe-identity/src/memory/attempts.rs	if live >= MAX_LIVE_ATTEMPTS {	if false {	-p meldframe-identity --test memory --test attempt_values	any number of sign-in attempts may be live at once
agents-cookie-as-bearer	crates/integrations/meldframe-http-agents/src/bearer.rs	match credential\.as_bearer() {	match credential.as_bearer().or(credential.as_cookie()) {	-p meldframe-http-agents --test bearer_hostile	a session cookie is read as an access token
agents-too-long	crates/integrations/meldframe-http-agents/src/bearer.rs	if token\.len() > MAX_ACCESS_TOKEN {	if false {	-p meldframe-http-agents --test bearer_hostile	a token of any length is sent on to the key set
agents-clock-units	crates/integrations/meldframe-http-agents/src/bearer.rs	now_ms / 1000, self\.mode)	now_ms, self.mode)	-p meldframe-http-agents --test bearer_grants	the token is judged by a clock in milliseconds
agents-tier-mode	crates/integrations/meldframe-http-agents/src/bearer.rs	mode: protected\.mode(),	mode: TierMode::Off,	-p meldframe-http-agents --test bearer_grants	the scopes of a token never narrow the cap of its grant
agents-revoked-as-pending	crates/integrations/meldframe-http-agents/src/admit.rs	return Err(AuthError::Denied(Denial::GrantRevoked));	return Err(AuthError::Denied(Denial::GrantPending));	-p meldframe-http-agents --test bearer_grants	a revoked grant is told as a pending one
agents-pending-admitted	crates/integrations/meldframe-http-agents/src/admit.rs	Admission::Active(grant) => grant,	Admission::Active(grant) | Admission::Pending { grant, .. } => grant,	-p meldframe-http-agents --test bearer_grants	an agent whose grant waits for the person is let in
agents-sign-in	crates/integrations/meldframe-http-agents/src/admit.rs	Admission::RequiresSignIn => return Err(AuthError::Denied(Denial::GrantRequiresSignIn)),	Admission::RequiresSignIn => return Err(AuthError::Denied(Denial::GrantPending)),	-p meldframe-http-agents --test bearer_grants	a subject that never signed in is told its grant is pending
agents-limit	crates/integrations/meldframe-http-agents/src/admit.rs	Admission::Limit => return Err(AuthError::Denied(Denial::GrantLimit)),	Admission::Limit => return Err(AuthError::Denied(Denial::GrantPending)),	-p meldframe-http-agents --test bearer_grants	a grant over the cap is told as a pending one
agents-cap-widened	crates/integrations/meldframe-http-agents/src/admit.rs	let held = access\.effective_tiers(cap);	let held = TierSet::all();	-p meldframe-http-agents --test bearer_grants	an agent holds every tier whatever its grant's cap
agents-tier-swapped	crates/integrations/meldframe-http-agents/src/admit.rs	(held\.change(), RiskTier::Change),	(held.read(), RiskTier::Change),	-p meldframe-http-agents --test bearer_grants	an agent that may read may change
agents-expiry	crates/integrations/meldframe-http-agents/src/admit.rs	\.with_expiry(access\.expires_at()\.saturating_mul(1000))	.with_expiry(access.expires_at())	-p meldframe-http-agents --test bearer_grants	a socket of an agent ends at the token's expiry read in seconds
agents-iat-units	crates/integrations/meldframe-http-agents/src/admit.rs	let iat_ms = access\.issued_at()\.saturating_mul(1000);	let iat_ms = access.issued_at();	-p meldframe-http-agents --test bearer_grants	the issue time of a token is compared to the bound of a grant in seconds
web-hsts	crates/integrations/meldframe-http-web/src/headers.rs	if self\.https {	if false {	-p meldframe-http-web --test headers	an https deployment sends no Strict-Transport-Security
web-nosniff	crates/integrations/meldframe-http-web/src/headers.rs	map\.insert(NOSNIFF, HeaderValue::from_static("nosniff"));	let _ = (NOSNIFF, \&map);	-p meldframe-http-web --test headers	an answer has no nosniff
web-csp-replaced	crates/integrations/meldframe-http-web/src/headers.rs	map\.insert(CONTENT_SECURITY_POLICY, self\.csp\.clone());	map.entry(CONTENT_SECURITY_POLICY).or_insert(self.csp.clone());	-p meldframe-http-web --test headers	a handler's own policy is kept
web-referrer	crates/integrations/meldframe-http-web/src/headers.rs	HeaderValue::from_static("no-referrer")	HeaderValue::from_static("origin")	-p meldframe-http-web --test headers	the referrer policy sends the origin
web-csp-script	crates/integrations/meldframe-http-web/src/headers.rs	script-src 'self' 'wasm-unsafe-eval'	script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'	-p meldframe-http-web --test headers	the policy lets an inline script run
web-dotdot	crates/integrations/meldframe-http-web/src/path.rs	|| decoded == "\.\."	|| false	-p meldframe-http-web --lib --test traversal	a path segment .. is read
web-hidden-file	crates/integrations/meldframe-http-web/src/path.rs	if decoded\.starts_with('\.') {	if false {	-p meldframe-http-web --lib --test traversal	a file whose name starts with a dot is served
web-hidden-chars	crates/integrations/meldframe-http-web/src/path.rs	meldframe_text::is_hidden_text(c) || 	false || 	-p meldframe-http-web --lib --test traversal	a path with a hidden or direction character is read
web-path-length	crates/integrations/meldframe-http-web/src/path.rs	if raw\.len() > MAX_PATH {	if false {	-p meldframe-http-web --lib --test traversal	a path of any length is read
web-path-depth	crates/integrations/meldframe-http-web/src/path.rs	if segments\.len() == MAX_SEGMENTS {	if false {	-p meldframe-http-web --lib --test traversal	a path of any depth is read
TABLE
MUTATIONS=${MUTATIONS%$'\n'}

# Mutants no test can tell from the original, one line each: name, tab, the reason. An entry that is killed fails the run
# (it is not equivalent, or a test was added: delete the line), and so does a name that is not in the table.
IFS= read -r -d '' EQUIVALENT <<'TABLE' || true
oidc-ascii	the three parts are decoded as base64url next, which refuses a non-ASCII character with the same error (token_malformed), so no input tells the two apart
TABLE
EQUIVALENT=${EQUIVALENT%$'\n'}

if [ "${1:-}" = "--list" ]; then
  cut -f1 <<<"$MUTATIONS"
  exit 0
fi

if [ "${1:-}" = "--validate" ]; then
  bad=0
  while IFS=$'\t' read -r name file from to tests what extra; do
    [ -z "$name" ] && continue
    if [ -z "$what" ] || [ -n "$extra" ]; then echo "FAIL: $name: a row has to have six fields"; bad=1; continue; fi
    if [ ! -f "$file" ]; then echo "FAIL: $name: $file does not exist"; bad=1; continue; fi
    case "$from$to" in *'#'*) echo "FAIL: $name: the pattern or the replacement holds the delimiter #"; bad=1; continue;; esac
    hits=$(grep -c -e "$from" "$file")
    if [ "$hits" -ne 1 ]; then echo "FAIL: $name: the pattern matches $hits lines of $file, not 1"; bad=1; fi
  done <<<"$MUTATIONS"
  dup=$(cut -f1 <<<"$MUTATIONS" | sort | uniq -d)
  if [ -n "$dup" ]; then echo "FAIL: names used twice: $dup"; bad=1; fi
  while IFS=$'\t' read -r name reason; do
    [ -z "$name" ] && continue
    [ -z "$reason" ] && { echo "FAIL: the equivalent $name has no reason"; bad=1; }
    cut -f1 <<<"$MUTATIONS" | grep -qx "$name" || { echo "FAIL: the equivalent $name is not in the table"; bad=1; }
  done <<<"$EQUIVALENT"
  [ $bad -eq 0 ] && echo "mutation table: $(cut -f1 <<<"$MUTATIONS" | grep -c .) rows ok"
  exit $bad
fi

want=("$@")
current=""
trap '[ -n "$current" ] && { rm -f "$current.mutation"; git checkout -- "$current"; }' EXIT
killed=0; survived=0; equivalent=0; broken=0
while IFS=$'\t' read -r name file from to tests what; do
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
  # The full pass runs the whole suite of the crate of the file (crates/<tier>/<crate>/...) and of the crates the row names.
  crate=$(printf '%s\n' "$file" | cut -d/ -f3)
  packages="-p $crate"
  for word in $tests; do
    case "$word" in meldframe-*) [ "$word" != "$crate" ] && packages="$packages -p $word";; esac
  done
  # A mutant that does not compile, or a cargo failure unrelated to it, is not a kill: build first.
  # shellcheck disable=SC2086  # $tests is a list of cargo arguments
  if ! cargo test --locked $tests --no-run >"$LOGS/mutation-auth-$name.build.log" 2>&1 </dev/null; then
    git checkout -- "$file"
    current=""
    echo "BROKEN:   $name does not build (see $LOGS/mutation-auth-$name.build.log)"
    broken=$((broken + 1))
    [ -n "${MELDFRAME_MUTATION_KEEP_GOING:-}" ] && continue
    exit 2
  fi
  # shellcheck disable=SC2086
  MELDFRAME_SEEDS=${MELDFRAME_MUTATION_SEEDS:-50} cargo test --locked $tests >"$LOGS/mutation-auth-$name.log" 2>&1 </dev/null
  status=$?
  # The full pass runs when the quick pass found nothing, and also when it stopped without a failing test (a test
  # binary that crashed hides the binaries after it), so BROKEN is only decided on the full suite.
  if [ $status -eq 0 ] || ! grep -qE '^test [A-Za-z0-9_:]+ \.\.\. FAILED$' "$LOGS/mutation-auth-$name.log"; then
    # shellcheck disable=SC2086
    cargo test --locked $packages --no-fail-fast >"$LOGS/mutation-auth-$name.log" 2>&1 </dev/null
    status=$?
  fi
  git checkout -- "$file"
  current=""
  reason=$(awk -F'\t' -v n="$name" '$1 == n { print $2 }' <<<"$EQUIVALENT")
  # Killed means at least one test really failed, not just a non-zero exit.
  if [ $status -ne 0 ] && grep -qE '^test [A-Za-z0-9_:]+ \.\.\. FAILED$' "$LOGS/mutation-auth-$name.log"; then
    killed=$((killed + 1))
    echo "killed:   $name ($what)"
    grep -E '^test [A-Za-z0-9_:]+ \.\.\. FAILED$' "$LOGS/mutation-auth-$name.log" | sed 's/^test /            /; s/ \.\.\. FAILED//' | head -3
    if [ -n "$reason" ]; then survived=$((survived + 1)); echo "SURVIVED: $name is listed as equivalent and a test kills it: delete its line in EQUIVALENT"; fi
  elif [ $status -ne 0 ]; then
    echo "BROKEN:   $name: the tests failed without a failing test (see $LOGS/mutation-auth-$name.log)"
    broken=$((broken + 1))
    [ -n "${MELDFRAME_MUTATION_KEEP_GOING:-}" ] && continue
    exit 2
  elif [ -n "$reason" ]; then
    equivalent=$((equivalent + 1))
    echo "equivalent: $name ($reason)"
  else
    survived=$((survived + 1))
    echo "SURVIVED: $name ($what)"
  fi
done <<<"$MUTATIONS"
echo "mutation check (auth): $killed killed, $equivalent equivalent, $survived survived, $broken broken"
[ $survived -eq 0 ] && [ $broken -eq 0 ]
