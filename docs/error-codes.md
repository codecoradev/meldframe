# Error codes of `meldframe-core` (module `check`)

Every `ApplyError` has a stable machine code, returned by `ApplyError::code()`. A `LoadError` (a stored file refused when it is loaded) has a code too: it reuses the code of the `ApplyError` it wraps, and adds the two codes at the end of the table. A code is a
SCREAMING_SNAKE string that starts with `E_`. Once released, a code never changes meaning and is never
reused; a variant may gain details, but its code stays. The English message may be reworded; match on the
code, not on the message.

A refused command leaves the file unchanged, so an agent can always correct the command and send it again.

A test in `crates/core/meldframe-core/tests/error_codes.rs` reads this table and fails if a variant (of either type) has no
row, a row has no variant, or two variants share a code. Add the row in the same change that adds the
variant.

| Code | Meaning and typical cause | What an agent should do next |
| --- | --- | --- |
| `E_NODE_NOT_FOUND` | A node id in the command does not exist. The id has a typo, or the node was removed by another actor. | Read the file tree again and use an id that exists. |
| `E_DUPLICATE_ID` | An added node, collection or variable uses an id that is already taken. | Choose a fresh id, or edit the existing one instead of adding it. |
| `E_PARENT_NOT_FOUND` | The new parent does not exist. | Read the file tree again and use an existing frame as parent. |
| `E_PARENT_NOT_FRAME` | The new parent exists but is not a frame; only frames hold children. | Add a frame first, or choose a frame as parent. |
| `E_CYCLE` | A reparent would make a node its own ancestor. | Pick a parent that is not the node or one of its descendants. |
| `E_TOO_MANY_NODES` | The file would hold more nodes than the limit. | Remove nodes, or split the work over several files. Read the limit with `whoami`. |
| `E_TOO_DEEP` | The tree would nest deeper than the limit. | Flatten the nesting; put the node higher in the tree. |
| `E_INVALID_ID` | An id is empty, too long, or uses characters other than letters, digits and `_-:.`. | Rewrite the id within those rules. |
| `E_NOT_FINITE` | A number is NaN or infinite. | Send a finite number. |
| `E_OUT_OF_RANGE` | A number is outside the range its field allows. | Send a value inside the range named in the message. |
| `E_TOO_LONG` | A string is longer than its limit: a text or a node name, or the name of a variable, a collection or a mode. | Shorten the string to the length named in the message. |
| `E_INVALID_COLOR` | A colour is not hex (`#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`). | Send the colour as hex. |
| `E_INVALID_POS` | A `pos` from a client has bad characters or a bad shape. | Do not send `pos`; use `before` or `after` and let the server compute the position. |
| `E_POS_TOO_LONG` | A `pos` is longer than the limit. A `pos` you sent is simply too long; a computed one means the gap between siblings is too crowded. | If you sent a `pos`, stop sending it and use `before` or `after`. If the server computed it, ask for the siblings to be rebalanced, then send the command again. |
| `E_BAD_REORDER` | A reorder is incoherent: more than one of `before`, `after` and `pos`, or the anchor does not exist or is not a sibling. | Send exactly one of them, and an anchor that is a sibling of the node. |
| `E_TOO_MANY_ENTRIES` | A list field holds more entries than allowed: `shadows` over its limit (4), the stops of a `gradient` over its limit (8), or the `columns` or the `rows` of a grid frame over its limit (24 tracks each); and in the variables, more than 32 collections in a file, 16 modes in a collection or 5,000 variables in a file. | Send fewer entries; merge or drop shadows, stops or tracks you do not need, or remove a collection, mode or variable you do not need. |
| `E_INVALID_FONT_WEIGHT` | `fontWeight` is not 100 to 900 in steps of 100. | Send one of 100, 200, 300, 400, 500, 600, 700, 800 or 900. |
| `E_INVALID_ASSET_ID` | `image.assetId` is not a lowercase hex SHA-256 (64 characters). | Upload the image first and use the asset id the upload returned. |
| `E_IMAGE_ON_TEXT` | An image fill was set on a text node; a text node cannot hold one. | Put the image on a frame or shape behind the text, or remove the fill. |
| `E_INVALID_GRADIENT` | A gradient has fewer than 2 stops, or its stop positions go back (a position below the one before). The message says which. A gradient with too many stops is `E_TOO_MANY_ENTRIES`, a position outside 0 to 1 or an angle outside -3600 to 3600 is `E_OUT_OF_RANGE`, a colour that is not hex is `E_INVALID_COLOR`. | Send 2 to 8 stops with positions from 0 to 1 in order (equal positions make a hard edge). |
| `E_GRADIENT_ON_TEXT` | A gradient was set on a text node; a text node is painted with its `fill` colour. | Put the gradient on a frame or shape behind the text, or remove it. |
| `E_INVALID_GRID` | A grid field is malformed. The message says which: a `fixed` track with no `size`, a `size` on a `hug` track, or a `cell` with only one of `col` and `row`. The words are `invalid grid: a fixed track needs a size`, `invalid grid: a hug track takes no size` and `invalid grid: a cell needs col and row together, or neither`. `layout: "grid"` itself is not refused: a frame with it, with or without tracks, is written. A track `size` outside its range (a fixed size from 0 to 100,000, a fill share from 1 to 100) and a cell `col`, `row`, `colSpan` or `rowSpan` outside 1 to 256 are `E_OUT_OF_RANGE` (named `columns.size`, `rows.size`, `cell.col`, `cell.row`, `cell.colSpan`, `cell.rowSpan`); more than 24 tracks on an axis is `E_TOO_MANY_ENTRIES`. A track or a cell with a member that is not in the model, a `kind` other than `fixed`, `fill` or `hug`, or a cell number that is not a whole number of 0 or more is refused as a malformed command before this check. | Send tracks of `{"kind": "fixed", "size": 120}`, `{"kind": "fill"}` (optional `size` is the share) or `{"kind": "hug"}`, a `cell` with both `col` and `row` or neither, and `layout: "grid"` on the frame. |
| `E_VARIABLE_NOT_FOUND` | A variable id does not exist: in a binding (`fill`, `radius`, `opacity` set to `{"var": id}`), in an alias, or in a command that names a variable (`renameVariable` too). The id has a typo, or the variable was removed. | Read the variables again and use an id that exists, or add the variable first. |
| `E_COLLECTION_NOT_FOUND` | A collection id does not exist (also in `renameCollection` and `renameMode`). | Use the id of a collection that exists, or add it first. |
| `E_MODE_NOT_FOUND` | A mode id is not a mode of the collection (also a `copyFrom` that is not, and the mode of a `renameMode`). | Use one of the mode ids of the variable's collection. |
| `E_INVALID_NAME` | A variable or collection name is not lowercase segments of letters, digits and single hyphens joined by `/` (such as `color/brand-500`), or is too long. Also the new name of `renameVariable` and `renameCollection`; the name of a mode is free text, and a mode name that is too long is `E_TOO_LONG`. | Rewrite the name in that form. |
| `E_DUPLICATE_NAME` | Another variable of the same collection has this name (in `addVariable` and `renameVariable`; a rename to the variable's own name is accepted). | Pick another name, or edit the variable that has it. |
| `E_TYPE_MISMATCH` | A value, an alias or a binding has another type than the variable or field it is for: a number for a colour variable, an alias to a variable of the other type, a colour variable bound to `radius`. The message names the field and both types. | Bind a variable of the type the field takes (`fill` takes a colour, `radius` and `opacity` take a number), or send a value of the variable's type. |
| `E_ALIAS_CYCLE` | An alias would make a variable depend on itself, directly or through other aliases in any mode. | Point the alias at a variable that does not (indirectly) alias this one. |
| `E_ALIAS_TOO_DEEP` | An alias chain would have more than 16 steps. | Alias a variable nearer the end of the chain, or give the variable a literal value. |
| `E_VARIABLE_IN_USE` | `removeVariable` of a variable that a node field is bound to or another variable aliases. The message names up to five of them. | Bind those fields to something else, or give the aliases a literal, then remove the variable. |
| `E_COLLECTION_NOT_EMPTY` | `removeCollection` of a collection that still holds variables. | Remove its variables first. |
| `E_DEFAULT_MODE` | `removeMode` of the default (first) mode of a collection, or `addMode` at index 0, which would put a mode before it. | Remove another mode, or add the mode at index 1 or later (or leave `index` out). |
| `E_INCOMPLETE_VALUES` | The `values` of an added variable are not exactly one for each mode of its collection. | Send one value for every mode id of the collection, and none for other ids. |
| `E_INVALID_MODES` | The modes of an added collection or a new mode are not valid: none, two with the same id, or an id that the collection already has. | Send at least one mode, each with its own id. |
| `E_NO_VARIABLES` | A variable command reached a caller that holds no variables (`check_command`, which knows nodes only). A server or replica never answers it. | Not for an agent: use the call that takes the file's variables. |
| `E_MISSING_POS` | A stored node has no `pos`, so its place among its siblings is undefined. Load only: the loader migrates an old file first, so this means a caller used `check_file` without migrating. | Not for an agent. The server refuses to open the file and keeps its bytes; an operator migrates or repairs the stored file. |
| `E_DUPLICATE_POS` | Two stored siblings have the same `pos`, so their order is undefined. Load only: the loader migrates an old file first, so this means a caller used `check_file` without migrating, or on a live tree where concurrent edits made equal `pos` values. | Not for an agent. The server refuses to open the file and keeps its bytes; an operator repairs the stored file. |

The server runs this load check in `Room::open` on the stored snapshot (after the old-file migration, so a snapshot written before position keys still opens; only the copy in memory is migrated). A file that fails it is not opened (`RoomError::BadSnapshot`, carrying the snapshot's sequence number and the code of the failure), its bytes are kept, and a call that needs the file is answered `unavailable` 503 (REST, MCP and the live socket alike); the code is in the server log for REST and MCP (the live handshake logs the error in its debug form), not in the reply. This case does not clear by itself: the file stays refused until an operator repairs it, so a caller that keeps retrying will keep getting the same answer.

## Gate refusal codes

The admission gate and the room refuse an op with a typed `Refusal` (`crates/core/meldframe-host`). A refusal
whose cause is the command itself carries the `E_` code of its `ApplyError` from the table above. The refusals
below are the gate's own: lower-case strings, as `ServerMsg::Error.code` carries them on the wire. They follow
the same rules: a code never changes meaning and is never reused, and a refused op writes nothing.

A test in `crates/core/meldframe-host/tests/refusal_codes.rs` reads this table and fails if a variant has no
row, a row has no variant, or two variants share a code.

| Code | Meaning and typical cause | What an agent should do next |
| --- | --- | --- |
| `forbidden` | The policy for the call's risk tier does not let this principal do it. Today a delete of a frame, of a node that is not in the file, or of a subtree above the small-delete limit is `Ask`, which the gate refuses here; a single-op delete through the server opens an approval instead (see the approval codes below) (a small delete is Auto; today only a frame can have children, so in practice every non-frame delete is small and every frame delete is Ask, and a relaxed delete whose node became a frame or gained children before the room applied it is refused with this code too); with no readable policy only reads pass. It also covers a call that is not allowed to the tool: a tool the server was not built with (left out of the build), or an op of a higher risk tier than its tool. | Do not retry the same call unchanged. Use a lower-risk call, ask the owner to change the policy, or, where the server offers the approval seam, expect `approval_required` instead and follow it. |
| `quota_exceeded` | The workspace used up its quota of ops. Retryable. | Wait, then send the same batch again; the refused batch was not counted. |
| `quota_ops_per_minute` | The workspace sent more ops in this minute than its rate allows (the count starts again at the next minute). Retryable. HTTP 429 with `Retry-After`. | Wait the time in the message (or `Retry-After`), then send the same batch again; the refused batch was not counted. |
| `batch_too_large` | One call carries more ops than the batch limit (100), or more than the ops per minute of the workspace (no minute can hold it). HTTP 413. | Split the batch into calls of at most the limit in the message. |
| `quota_storage` | The workspace used up its storage: the bytes of the ops it wrote. The op log only grows, so removing content does not free room, and a remove is refused too once the storage is used up. HTTP 413. | Do not retry. Ask the owner for more room. |
| `files_full` | The workspace already holds the most files it may (500): the first op written to a new file id is refused, as is `POST /v1/files` and `create_file` (see the file list codes). Nothing was written, and the refusal counted nothing against the workspace's rate or storage. A build without the cargo feature `files` has no limit. A file that is there already still takes ops. HTTP 409. Not retryable until a file is deleted. | Delete a file you do not need (`delete_file`; an agent's delete waits for a person to approve it), or write to a file that already exists. Send the ops again after making room. |
| `conflict` | A node the command touches was changed by another op after the `ifSeq` the caller sent. | Read the node again, rework the command on the new state, and send it with a fresh `ifSeq`. |
| `invalid` | The op is malformed before it is applied: an empty batch, an empty or repeated idempotency key, an op that depends on itself, an empty or repeated dependency key, or more than 512 dependencies. | Fix the op as the message says and send it again. |
| `dependency_rejected` | A dependency was not applied for this actor: it was refused, never sent, or belongs to another actor. | Resend the dependency first, or send the op without it. |

## Approval refusal codes

A call whose policy is Ask can be sent through the approval seam (`Approvals::submit` in
`crates/core/meldframe-host/src/approvals`) instead of straight to the gate. The seam adds three codes, same rules as the
gate codes: lower-case strings, never changed in meaning, never reused, and a refused op writes nothing. Every
other refusal passes through with its own code (`forbidden` for a Deny policy, `quota_exceeded`, `invalid`).
Each of the three carries the approval id. A call sent straight to the gate is unchanged: Ask is `forbidden`.

Besides the three codes the seam has one more, `approval_limit`: too many approvals are open (20 for an actor, 100
for a workspace, 2,000 in all), and an op key of more than 100 characters opens no approval and is refused
as `forbidden` (over MCP the op key is the call key plus `:` and the index of the command, so a call key near 100
characters is refused too). None of the codes is a reason to retry by itself: the call stays refused until the owner has
answered. `Approvals::decide` takes the person's answer; `Approvals::answer` does the same for a `PersonRef`, the view that
`Principal::as_person` makes for a person and for no other principal (so the signature is the check, and an agent has
nothing to pass), and refuses the actor that asked and an approval of another workspace. A pending or approved approval lives for the ttl the
caller gives it; `Approvals::prune` keeps a finished one one more ttl, so a retry in that time meets
`approval_denied` or `approval_expired`, and after it the same op asks again. An approval covers the exact op:
the same key, command, `ifSeq` and dependencies. A new idempotency key makes a new op, so a denied ask can be
asked again with a new key. An approval is not tied to the state of the tree: a retry without `ifSeq` is admitted
even if the node gained content after the ask. An approved op that the room then refuses (`conflict`, `invalid`) has
spent its approval, and after a server restart the approvals are gone: the same call asks again under a new id.

The server uses the seam for a call of exactly one op that deletes (a frame, or a subtree above the small-delete
limit) through a Change tool, over REST, WebSocket and MCP. The codes answer with HTTP 403 and `approvalId` in the
error (`approval_limit`: HTTP 429, no id) and none is `retryable`: a client must not send the call again by itself,
only after the owner has answered. A call of several ops that holds such a delete is still `forbidden`: an approval
covers one op, and the ops of the call are counted as sent (a retry of ops already written still counts them). A
delete of a node that is not in the file is not asked about and keeps its refusal. The owner answers with
`Server::decide_approval` (approve or deny; it takes a `PersonRef`, so only a person answers; a person does not answer
an approval their own request opened, which is `OwnRequest`: the same workspace and the same actor). The person's
routes for it are in the next section; no tool offers it, because an agent would try it. The ttl is 15 minutes (`APPROVAL_TTL_MS`). The retry must be the same op, and the approval is not tied to the state
of the tree: a retry without `ifSeq` can delete a frame that gained content after the ask, so send the retry with the
same `ifSeq` (tying an approval to the subtree it was asked about is a follow-up). Each step is in the call log: `approval_required` is
an ask, `approval_denied`, `approval_expired` and `approval_limit` are denies, and the owner's answer is an entry of
the tool `decide_approval`.

A test in `crates/core/meldframe-host/tests/approval_codes.rs` reads this table and fails if a code has no
row or a row has no code.

| Code | Meaning and typical cause | What an agent should do next |
| --- | --- | --- |
| `approval_required` | The policy for the call is Ask and the owner has not approved it. An approval is pending; sending the same op again while it is pending returns the same id. | Wait for the owner's decision, then send the same op again (same key, command, `ifSeq` and dependencies). An approval admits one call, once; a second call asks again. |
| `approval_denied` | The owner denied this op. It stays refused. | Do not retry it. To ask again, send a new op with a new key. |
| `approval_expired` | The approval ran out (pending or approved) before it was used. It stays refused. | Send a new op with a new key to ask again. |
| `approval_limit` | Too many approvals are open: 20 for the actor, 100 for the workspace, 2,000 in all. A transport answers HTTP 429. Not retryable by itself. | Wait until the owner answers one of the open approvals or one runs out, then ask again. Do not send more deletes meanwhile. |

## Approval routes (ADR-0022, slice 17)

The routes of `meldframe-http-approvals` are the person's: `GET /v1/approvals` lists what waits in the workspace of the
credential, oldest first, at most 100, each as `{id, actor, file, kind, nodeId, state, createdAt, expiresAt}` (`kind` is `remove_file` for an agent's delete of a whole file, ADR-0029, with `nodeId` the file's name) and never
the command, a name, a text or the idempotency key, and `POST /v1/approvals/{id}/decision` with
`{"decision": "approve"}` or `{"decision": "deny"}` answers one. They take the session cookie of a signed-in person
only: a request with an `Authorization` header is judged as a bearer token alone and is `person_required`, an agent's
and a development token that names a person alike, and a `POST` must come from the page of the server (`origin_not_allowed`,
before any body is read). The body is at most 64 bytes of `application/json` and says exactly that one member once; any
other member, a repeated one, an escape in the word, another word or text after the object is `bad_request`. Every
answer is `Cache-Control: no-store`. The codes of the transport apply as they are (`unauthenticated`, `rate_limited`,
`too_large`, `request_timeout`, `bad_request`, `method_not_allowed`, `origin_not_allowed`, `unavailable`); these are
the ones that are new here.

| Code | Status | Meaning and typical cause | What the caller should do next |
| --- | --- | --- | --- |
| `person_required` | 403 | The same code as the grants routes. The credential is not a signed-in person's session: a bearer token of any kind, or a credential whose kind is not a person's. | Sign in as a person in the page and answer from there; an agent never answers. |
| `approval_not_found` | 404 | No approval of the credential's workspace has this id: it never existed, belongs to another workspace, or is gone. The answer is the same for all three. | List again. |
| `approval_own_request` | 403 | The approval was opened by an actor with the same workspace and actor as the person answering. | Another person answers it. |
| `approval_not_pending` | 409 | The approval was answered, was used, was denied when its agent's grant ended, or ran out; `error.state` says which of `approved`, `denied`, `expired` or `consumed`. A second answer to the same approval is this, whatever it says. | List again; the agent asks again with a new key if it still wants the change. |
| `unsupported_media_type` | 415 | The body of a decision is not declared as `application/json` (none, another type, or two `Content-Type` headers). | Send `Content-Type: application/json`. |

An id that is not `apr_` and 32 lower-case hexadecimal digits is `bad_request` before the state machine is asked, and no
answer repeats the id the caller sent. The person's answer is an entry of the call log, tool `decide_approval`, with
the person's actor. `Server::deny_open_approvals_of` (the end of a grant, for its agent's actor) denies the open ones
of one actor and logs each in the decision log with no one named; nothing calls it yet.

## Transport codes

The HTTP adapter (`crates/integrations/meldframe-http` (tests in `apps/server/tests`)) answers REST and WebSocket calls with one JSON shape,
`{"error": {"code", "message", "retryable"}}`, and an HTTP status (a WebSocket reply frame carries the same body
plus `id` and `status`). A gate refusal keeps its own code from the tables above; the statuses are `forbidden` 403,
`quota_exceeded` and `quota_ops_per_minute` 429, `batch_too_large` and `quota_storage` 413, `conflict` 409, `invalid` 400, `dependency_rejected` and every `E_` code 422. The codes below
belong to the transport; same rules: a code never changes meaning and is never reused. A call refused before it reaches the submitter (`unauthenticated`, `origin_not_allowed`, `client_kind_refused`, `client_too_old`, `rate_limited`, `too_large`, `bad_request`,
`request_timeout`, an over-cap `unavailable`) wrote nothing. `timeout`, `unavailable` and `internal` can come after the
earlier ops of a batch were written (each op is its own durable write), and after `timeout` the job may still finish:
send the batch again with the same keys.

| Code | Status | Meaning and typical cause | What an agent should do next |
| --- | --- | --- | --- |
| `unauthenticated` | 401 | No token, or one that is unknown or revoked. | Send a valid token as `Authorization: Bearer <token>`. |
| `origin_not_allowed` | 403 | A request that signs in with the session cookie (ADR-0022, slice 4) did not come from the page of this server: the request is not a `GET` or a `HEAD`, or it asks to upgrade (a socket upgrade is one), and its `Origin` is not exactly the server's public origin (`Config::public_origin`, set by the host's configuration; a `null` or empty `Origin`, another scheme, host, port or case, a trailing dot or slash, a user name, and two `Origin` headers all fail), or it has no `Origin` and no single `Sec-Fetch-Site: same-origin`. The check comes after the cookie is read and before the authenticator is asked, so it holds for any cookie, valid or not, and what the request said of its origin is never repeated in the answer. A cookie that is malformed, repeated, over the size caps or named otherwise is `unauthenticated`, not this. It is never given for a bearer token, which no page can add to a request it did not make, nor on `/mcp`, which takes no cookie. Not retryable as sent. | Do not retry. An agent signs in with a bearer token; a page sends the request from the origin the server serves. |
| `client_kind_refused` | 403 | The token is valid, but the server does not accept the kind of client it belongs to (`web`, `desktop` or `agent`, set by the operator in `MELDFRAME_CLIENT_KINDS`). The kind comes from the credential the server holds, never from a header, a query, a body field or a user agent, so sending another claim changes nothing. It comes after `unauthenticated` (an unknown token never learns the list) and before the principal's budget is spent, on REST, `/mcp`, the submit socket and the live socket alike; on a socket it is the status of the handshake. The message names the refused kind and lists the accepted ones. Not retryable. | Do not retry. Use a credential of an accepted kind, or ask the operator to accept this kind. |
| `client_too_old` | 403 | The token is valid and its kind is served, but the server sets a minimum version for that kind (`MELDFRAME_MIN_CLIENT_VERSION`) and the call did not reach it: the version it states is below the minimum, or it states none, or what it states is not `major.minor.patch`. A client states its version in the `X-Meldframe-Client-Version` header (`0.3.0`: three decimal numbers, no prefix, pre-release part or space; a repeated header counts as none). Only a kind with a minimum is asked for a version, so a web or agent credential is never refused by this when only `desktop` has a minimum. The version is the caller's own claim and is not trusted for anything else: the kind it is judged as comes from the credential. The code comes after `unauthenticated` and `client_kind_refused` and before the principal's budget is spent, on REST, `/mcp`, the submit socket and the live socket alike (a handshake status on a socket). The message tells the person to update and names the minimum, and the build's version when it was read as numbers; it never repeats an unreadable value. Not retryable: only an update changes the answer. | Do not retry. Update the app to the version the message names; a client that states no version has to send the header. |
| `grant_pending` | 403 | The bearer token is good (ADR-0022, slice 15c: signature, issuer, `aud` equal to the `/mcp` resource, times, life of at most 24 hours) and its person has not yet allowed this client: the token made, or found, a pending grant. Never a challenge, so the client does not start authorization again. Not retryable until the person acts. | Ask the person to open the Connected agents screen and allow the client; then send the same call again. |
| `grant_revoked` | 403 | The grant of this person and client is revoked, denied or ended with the person, or the token is not later than the bound of the pair (a token issued before the revoke, or within 60 seconds after the confirmation or the person's approval, never acts as a later grant). Read from the grant table on every call, so it takes effect on the next call. No challenge. | Ask the person to allow the client again; a token issued after that works. |
| `grant_requires_sign_in` | 403 | The token's subject is no person of this server: an agent's token never makes a person. No challenge. | The person signs in to the web editor once, then the client is tried again. |
| `grant_limit` | 403 | A new pending grant would pass the cap of 20 grants for a person (or 100 for a workspace). Nothing was written. No challenge. On `POST /v1/grants/{id}/allow-again` the same cap is `409` (the call is a decision that conflicts with the table, not a credential that is refused). | The person removes a grant they no longer use. |
| `person_required` | 403 | `/v1/grants` and its routes (ADR-0022, slice 16a) are a person's: the credential is an agent's, whatever its grant, cap or actor name says (the kind is the credential's). Nothing was read or changed. | Sign in to the web editor and decide there. |
| `grant_not_found` | 404 | The grant id names no grant of this person in this workspace. A grant of another person or workspace looks the same. | List the grants again. |
| `grant_wrong_state` | 409 | The grant's state does not allow the decision (a second approval, an approval after a deny, a deny of an active grant, a revoke of a pending one, an Allow again of a grant that is not revoked or whose client is allowed already). The body has the grant's `state` (`pending`, `active` or `revoked`) beside the usual members. Nothing was written. | Read the list and decide what the state allows. |
| `revoke_not_retryable` | 409 | `POST /v1/grants/{id}/retry-revoke` (ADR-0022, slice 16b) asked for another call to the sign-in provider that is not owed: it was confirmed, cancelled by an Allow again, or never owed (a denied pending grant). The body has the call's `state` (`none`, `confirmed` or `cancelled`) beside the usual members. A grant that is not revoked is `grant_wrong_state` instead. Nothing was written. | Read the list: a confirmed call is done, and a client the person allowed again has a new grant. |
| `cap_not_allowed` | 403 | The cap names a tier the person's own credential does not hold. A person holds every tier today, so no call is refused by this yet. | Choose fewer tiers. |
| `person_disabled` | 403 | The person was disabled: they decide nothing, and their grants are revoked. | Ask the operator. |
| `agent_required` | 403 | `/mcp` of a server that has the OAuth resource configured (`MELDFRAME_PUBLIC_ORIGIN` and `MELDFRAME_OIDC_ISSUER`) takes an agent's credential only; this one is a person's. No challenge. | Connect with an agent's access token. |
| `rate_limited` | 429 | The peer address or the principal used up its budget. The refusal comes before the body is read. `Retry-After` says when. | Wait, then send the same call again. |
| `not_found` | 404 | `GET /v1/files/{file}` named a file that has no ops in the caller's workspace (a file of another workspace looks the same), or `PUT /v1/files/{file}/batches/{n}/review` named a batch the file does not have. Reading writes nothing. | Write to the file first, or use the right name; list the batches and use a number they show. |
| `too_large` | 413 | The body or frame is over the size limit. | Send fewer ops per call. |
| `bad_request` | 400 | The body or frame is not the documented JSON (also an unknown field). | Fix the call as the message says. |
| `request_timeout` | 408 | The body of the request took too long to arrive. | Send the call again. |
| `timeout` | 504 | The call took longer than the time limit. | Send the same batch again with the same keys; ops already written come back as `written: false`. |
| `unavailable` | 503 | The store is down, the server is full, or too many calls are in flight (global or per principal, REST and the live handshake; the live calls after the handshake have their own slots and are skipped and tried again, never answered with this code); not a refusal of the call. A store error that says retrying cannot succeed is `invalid` 400, not retryable. | Wait, then send the same call again. |
| `stream_limit` | 503 | Only on the handshake of `GET /v1/live/{file}`: the live streams of the file (64) or of the server (1,024) are all taken. Retryable, no `Retry-After`: it clears when a connection leaves. | Connect again later; close a socket you no longer use. |
| `file_limit` | 503 | Only on the same handshake: the workspace already holds its 32 open files, or the server its 256 (see Server limits). Retryable, no `Retry-After`: a file closes after 5 minutes with no use. | Wait, or use a file that is already open. |
| `server_busy` | 503 | Only on the same handshake: every place for calls in flight (global or per principal) was taken. `Retry-After` is 1 second. | Connect again after the time named. |
| `connections_full` | 503 | Any request, answered by the listener before it reads one: the server already holds `MELDFRAME_MAX_CONNECTIONS` connections. The body is the usual error shape, `Retry-After` is 1 second, and the connection is closed. No HTTP request was read, so nothing was done. | Connect again after the time named, with some random spread. |
| `connections_per_address` | 429 | The same, for an address that already holds `MELDFRAME_MAX_CONNECTIONS_PER_CLIENT` connections (behind a proxy the address is the proxy's). | Close a connection you no longer use, then connect again. |
| `internal` | 500 | The call failed inside the server. | Send it again later; report it if it repeats. |

Notes on the transport. `timeout` covers the time from the start of the blocking job, including any wait for the
server's lock; the job is not cancelled and keeps its in-flight slot until it ends. A WebSocket reply frame carries
`id`, `status` and the body but not `Retry-After`. On a WebSocket the per-address limit is spent at the handshake only;
frames are limited per principal, and a connection is closed after several limited frames in a row or when idle.

The grants routes (ADR-0022, slice 16a, `meldframe-http-grants`; a person's, by the sign-in cookie) answer in the transport's shape and with `Cache-Control: no-store`: `GET /v1/grants` 200 with `{"grants": [...], "total": n}` (the person's grants in the workspace of the credential, live first, at most 100); `POST /v1/grants/{id}/approve` and `/allow-again` 200 with `{"grant": {...}}` and an optional body `{"cap": ["read", "change", "delete"]}` (no body is Read only; a tier named twice, an unknown word, an empty list or another member is `bad_request` 400); `POST /v1/grants/{id}/deny` 200 with `{"grant": {...}}`; `DELETE /v1/grants/{id}` 204. A change that does not come from the page is `origin_not_allowed` 403 before the body is read; an id that is not the shape of a grant id is `bad_request`; a body over 256 bytes is `too_large`; a credential that is not a person's is `person_required`. A call refused here wrote nothing. `POST /v1/grants/{id}/retry-revoke` (slice 16b, no body) is 200 with `{"grant": {...}}`: a revoked grant whose call to the sign-in provider is queued or failed is made due now, with the count of attempts started over; the view of a grant also says `idpRevoke` (`none`, `queued`, `confirmed`, `failed` or `cancelled`), `idpAttempts` and `idpNextAttemptAt`. A confirmed, cancelled or never owed call is `revoke_not_retryable` 409.
The review setter, `PUT /v1/files/{file}/batches/{n}/review` with `{"state": "unreviewed" | "accepted" | "needs_review"}` (ADR-0021; a route, not an MCP tool), answers in this shape too: 200 with `{"batch": row, "unreviewedCount": n}` (the same state again is a 200 that takes no `rev`); `forbidden` 403 for a caller that is not a person (an agent, whatever its actor is called; a development token is a person only when `MELDFRAME_REVIEWERS` lists its actor by exact match, so every development token is an agent when it is unset) and for a deployment whose policy denies `batch_review`, before the number or the body is looked at, so such a caller learns nothing about which batches exist; `not_found` 404 for a batch number the file does not have in the caller's workspace (a batch of another workspace looks the same); `invalid` 400 for a state outside the three, extra fields, a number that is not plain ASCII digits without a leading zero (`+1` and `01` are not spellings of 1) or a bad file name; `bad_request` 400 for a body that is not a JSON object; `too_large` 413 for a body over 1 KiB and `request_timeout` 408 for a body that does not arrive in time, as on the other routes. The call log holds the actor, `batch_review`, the file and the outcome code of each call, with no number and no state.
`GET /v1/live/{file}?after={seq}` answers its handshake with these codes (`stream_limit`, `file_limit` or `server_busy`, all 503 and retryable, when the stream cap is reached, the open-file cap is reached or no call place is free, each with a message that names the cause; `unavailable` 503 when the store cannot be read; `bad_request` 400 for a bad file name or a non-numeric `after`); after the upgrade, a message it cannot take gets an `error` frame with `bad_request` and the socket stays open (`subscribe` before a `resync` marker is one). A `subscribe` that costs more than the budget has left gets `rate_limited` (retryable, socket open, `retryAfterMs` says when); one the server cannot take now gets `unavailable` (retryable, socket open, `retryAfterMs` is the poll interval) when the server is busy, and costs one frame then, not four, or `unavailable` and a close when the stream could not be restarted or ended before the socket was ready: the text is fixed, and the client connects again with its last sequence number. A socket closes without a frame when a poll timed out or failed. A client that did not read what was sent to it (a send ran past `ws_send_timeout`, 10 s) is sent a close frame with code 1013 and the reason "the client did not read in time, reconnect" on this socket and on `/v1/ws`; the frame has to fit in what the client's connection can still take, so a client that reads nothing at all is dropped with no close frame (a browser reports 1006). A server that is shutting down sends code 1001 instead.
A browser cannot set `Authorization` on a WebSocket, so there is no browser client on this path until Gatehouse; an
`Origin` check belongs with it.

A credential that ends ends the sockets it opened (ADR-0022, slice 3b), on `/v1/ws` and on `/v1/live/{file}` alike. The
server sends a close frame with code 4401 (in the range the protocol leaves to applications) and one of two reasons:
`session_ended`, when the sign-in session of the cookie that opened the socket was revoked (logout, sign out everywhere,
a back-channel logout), reached its idle or its absolute limit, or has no one to vouch for it any more; and
`token_expired`, when the bearer token that opened the socket reached its expiry. A revocation that the bus carries
closes the sockets of that session at their next look between frames (`Config::session_poll`, 250 ms by default, on
`/v1/ws`; the live poll, `LiveConfig::live_poll`, 250 ms by default, on `/v1/live`); a socket that is inside a call (up
to `Config::timeout`) looks again when the call returns. A revocation whose message is lost, and a session that reached
its idle or absolute limit while its socket was silent, are found at the next frame the client sends, which is not
carried out, or with none at the recheck (`Config::session_recheck`, 60 s by default), so up to a minute later. The close is final for that credential: a client with a bearer token connects again with a fresh
token, and a page signs in again. A close with this code is not retryable with the same credential. Only a frame that
the client sent as its own work (an op or a request that the server could read, and that the budget let through)
restarts the idle limit of a session; pings (of the protocol, or the JSON `ping` of the live socket), text that is no
message and anything the server sends do not.

## Static file codes

`meldframe-http-web` (ADR-0022, slice 13b) serves the files of the built editor (`GET` and `HEAD`, no token: they are the page, not the data) and answers a refusal in the shape of the transport (`{"error": {"code", "message", "retryable": false}}`, `Cache-Control: no-store`), with the same four response headers as a file. The message says nothing about the path or the directory. `not_found`, `bad_request` and `internal` are the transport's codes with their meaning kept (a request that is not an API call); the other three are new. A request that hyper cannot parse (a space or a backslash in the request line) is refused by hyper with a bare 400, before this crate sees it.

| Code | Status | Meaning and typical cause | What to do next |
| --- | --- | --- | --- |
| `not_found` | 404 | No such file in the build, or a directory, or a name that starts with a dot, or a link that leaves the directory. All of these look the same. | Ask for a file the build has (`/`, `/assets/...`). |
| `bad_request` | 400 | The path is not one this server serves: a bad percent escape, text that is not UTF-8, a control character, `\`, `:`, an encoded `/`, or a `.`, `..` or empty segment. | Send a plain path. |
| `uri_too_long` | 414 | The path is over 1,024 bytes or has more than 16 segments. | Send a shorter path. |
| `method_not_allowed` | 405 | Not `GET` or `HEAD`. The answer has `Allow: GET, HEAD`. | Use `GET`. |
| `range_not_satisfiable` | 416 | A `Range` that starts at or past the end of the file (any range of an empty file). The answer has `Content-Range: bytes */<length>`. | Ask for a range inside the file, or none. |
| `internal` | 500 | The file exists but could not be read. | Try again later. |

## Server limits

`Server` (`apps/server`) checks these before it opens a room, so a refused call costs no store read. A name the server refuses is `RegistryError::InvalidName`; a
batch the server refuses is a `Refusal::BatchTooLarge` (code `batch_too_large`, HTTP 413, never retryable); a room limit is a
`RegistryError`, which a transport answers as `unavailable` (503, retryable) because it clears when a room closes
(`Server::close`, or idle eviction after 5 minutes). There is no `Retry-After` on these 503s yet: `Failure::Unavailable` carries no hint and `meldframe-http` is at its size ceiling.

| Check | Typed error | Transport code | What a caller should do next |
| --- | --- | --- | --- |
| Workspace or file name is empty, over 128 bytes, only whitespace, holds a control character (NUL included) or a hidden character (the one set of `meldframe_text::is_hidden_text`: bidi controls, zero-width marks, U+2028/2029, U+FEFF, the soft hyphen, the Arabic format characters, the Hangul filler, the tag characters), or has a run of more than 4 combining marks; a file is also not `.` or `..` (`Server::open`, `submit_tool` and `subscribe`; `with_room` finds nothing; a transport sends `invalid` 400, not `unavailable`). The REST and WebSocket adapters check file names further (no slash) before this. | `RegistryError::InvalidName` | `invalid` | Use a valid name. |
| A call has more than 100 ops (`MAX_BATCH_OPS`, the MCP `batchLimit`; this applies to REST too). Checked before any key is looked up and, for an atomic batch, before the room is opened (`Server::precheck`). The same code, with the rate as the limit, for a call with more ops than the ops per minute of its workspace (no minute can hold it); the gate decides that one after the room is opened and the keys looked up, and ops that replay an earlier key do not count. | `Refusal::BatchTooLarge` | `batch_too_large` | Split the batch. |
| A Read-tier tool submits ops that are writes whatever the tree (anything but a delete). Refused before the room is opened, with the same `forbidden` refusal as before; so a Read tool that sends already-applied non-delete ops again gets `forbidden`, not `written: false`. | `Refusal::Forbidden` | `forbidden` | Use a Change-tier tool. |
| The workspace already holds `MAX_ROOMS_PER_WORKSPACE` (32, `Server::with_workspace_rooms`) open rooms. Other workspaces are not affected. Rooms idle for 5 minutes are closed first when an open hits a cap (and by `Server::tick`), so a workspace that only reads or streams gets its slots back. | `RegistryError::WorkspaceFull` | `unavailable` | Wait, or close a file. |
| The server holds `MAX_OPEN_ROOMS` (256) open rooms in all. | `RegistryError::Full` | `unavailable` | Wait, then send the call again. |

The handshake of the live socket (`GET /v1/live/{file}`) answers the two room limits above with `file_limit`, and a full stream cap with `stream_limit` (see the transport codes); REST and MCP keep `unavailable`.

## MCP tool errors

An MCP tool call that fails returns a tool error (`isError: true`) whose structured body is `{"ok": false, "error": {"code", "message", "retryable", ...}}`: the same shape as the transport above. A refusal keeps its code from the tables above (`conflict`, `forbidden`, `E_...`) and adds, when they apply, `index` (the command of an atomic batch that would be refused, from 0), `nodeId` (a conflict), `approvalId` (an approval refusal, but not `approval_limit`) and, from `apply_commands` with `ifSeq`, `currentSeq`, `current` (the node now, `null` if removed) and `changes` (`seq`, `actor`, `command` of each op since `ifSeq` that touched the node). REST carries `nodeId` and `index` too. Two codes are worded by the MCP tools: `invalid` also covers a missing, empty, doubled, over-long or hidden-character idempotency key (or `ifSeq`), an `ifSeq` more than 2,000 changes behind the file, an `ifSeq` that cannot guard a command of a non-atomic call (with its `index`), a batch of 0 or more than 100 commands, a bad file name, an `ids` list of 0 or more than 100, and a bad `note` of `apply_commands` (empty after trimming, over 500 characters, over 3 line breaks, a control or hidden character, more than 4 combining marks in a row, or any note on a server that keeps none; the call writes nothing; the answer of a call that wrote carries `batch` `{n, note}` (`note` is `kept`, `kept_earlier` or `none`) or `null` when no header was kept (the header write failed, no slot was free, or the call timed out; send the same call again with the same key), and a call that failed after writing some commands, a non-atomic one or an atomic one whose store failed part way (503), adds `error.batch` `{n, written}` when a header was kept; ADR-0021); `bad_request` covers arguments that do not fit the input schema (an unknown field, a wrong type) and a command that is not a command (with its `index`). A call refused before MCP sees it (`unauthenticated`, `client_kind_refused`, `rate_limited`, `too_large`) is an HTTP answer in the transport shape, not a tool error.

## Replica codes

The client-side `Replica` (`crates/core/meldframe-history/src/sync`) refuses a new local op (`apply`, `undo`, `redo`) with a `SubmitError`, and a `resync` with a `ResyncError`. An invalid command keeps the `E_` code of its `ApplyError` from the table above, and a bad snapshot keeps the code of its `LoadError`; the replica adds the two codes below, with the same rules: a code never changes meaning and is never reused, and a refused call changes nothing (the op is not applied, queued or recorded in the history; the replica is left as it was).

The app layer (`meldframe-app`) words a refusal of a document action as `Event::Refused { code }` and has no wire code for these: a full queue is `outbox_full` (a list action, such as moving a selection, is checked whole first), and a refused `Action::Reload` carries the `E_` code of the `ResyncError`. A refusal about variables keeps its `E_` code from the first table (`Action::SetMode` and `Action::EditVariables` too), and `Action::EditVariables` answers `not_a_variable_command` for a command that is about nodes. `Action::SetProperty` refuses an opacity outside 0 to 1, and a clip, a layout direction, a gap, a padding, an alignment or a justification on a node that is not a frame, with `invalid`. Its fill refusals have codes of their own: `no_image` (the Image type on a node that has none), `gradient_on_text` (a linear or radial type on text, or any command the core refuses as `E_GRADIENT_ON_TEXT`), `no_gradient` (a gradient edit on a node without one), `min_stops` (fewer than 2 stops), `limit` (more than 8 stops, or more than 4 shadows) and `not_found` (a stop or a shadow that is not there: a set or a remove past the end of the list). A shadow or a border the core does not take (a blur below 0, a width below 0, a colour that is not hex) is `invalid`. The Variables panel adds two codes of its own: `invalid_value` (`Action::SetVariableValue` with text that is not a number for a number variable) and `not_bindable` (`Action::BindProperty` for a field the node kind has no use for, a radius on text); the rest of its refusals are the codes of the document checks, as they are for any edit (for example `E_TYPE_MISMATCH`, `E_VARIABLE_NOT_FOUND`, `E_MODE_NOT_FOUND`, `E_ALIAS_CYCLE`, `E_INVALID_COLOR`, `E_NOT_FINITE` and `E_OUT_OF_RANGE`; the first table is the list) or `not_found` for a node. The manage actions of the panel (`CreateCollection`, `AddMode`, `RemoveMode`, `AddVariable`, `RemoveVariable`, `RemoveCollection`) add no code: they mint the ids themselves (the caller sends none) and answer with the `E_` codes of the first table (`E_INVALID_NAME`, `E_DUPLICATE_NAME`, `E_COLLECTION_NOT_FOUND`, `E_VARIABLE_NOT_FOUND`, `E_MODE_NOT_FOUND`, `E_DEFAULT_MODE`). Without `detach`, `RemoveVariable` of a used variable stays `E_VARIABLE_IN_USE` and `RemoveCollection` of a collection that holds variables stays `E_COLLECTION_NOT_EMPTY`. With `detach` the app first unbinds the node fields and gives the aliases a literal, then removes, all as one undo step; a group that does not fit the queue of ops is `outbox_full` and nothing is applied. The bind picker of a field (`Action::OpenPicker`) refuses with `not_found` (no such node), `not_selected` (the node is not the one that is selected) and `not_bindable` (the node kind has no use for that field); a `Action::BindProperty` that is refused leaves the picker open. `Action::ImportVariables` (the Import variables dialog, D8) applies nothing and keeps its reason in `AppState::variables_io.import`: `empty_text` (no text), `E_IMPORT_TOO_LARGE` (over 256 KiB), `E_IMPORT_TOO_MANY` (more than 50 variables, or more than 55 commands: the browser sends one request for each op and the server's burst is 60; the text goes through the agent tool `import_tokens` instead), `outbox_full` (the list does not fit the queue of ops), or the `E_` code of the first command the file refuses, named by the collection, mode or variable the text gave it (`E_DUPLICATE_ID` for a name that is already there, `E_TOO_MANY_ENTRIES` past a ceiling of the file); text that holds no variable the model can take is not a refusal but the status `nothing`, with the report. `Action::OpenVariablesExport` refuses with `out_of_sync` while the app is halted, and a file whose variables are over the limit opens the dialog with `E_EXPORT_TOO_LARGE` in `VariablesExportDialog::error` and no text. The image picker (`Action::OpenAssets`, E2.5) refuses with `not_found`, `not_selected` and `image_on_text` (text takes no image), and `Action::SetImageFill` with `not_found`, `image_on_text` and `invalid_asset_id` (the id is not a lowercase hex SHA-256: the core's `E_IMAGE_ON_TEXT` and `E_INVALID_ASSET_ID` as the app layer words them, like `gradient_on_text`); whether the asset exists is the server's to say, so a well-formed id the workspace does not hold is taken and the canvas reports `asset_not_found`. A failed list fetch is not an event: its code (`unauthenticated`, `unavailable`, ...) is kept in `AppState::assets.error`, and so is `invalid`, which the app layer gives a page that is not what the server could have sent (an id that is not a lowercase hex SHA-256, a type other than png, jpeg, webp or gif, more than 200 assets, a cursor that is not the last id, or a page that does not follow the list held): the request ends, what was read stays and `Action::RetryAssets` asks again. The list stops at 500 assets (`AppState::assets.capped`), which is no error. `Action::OpenExport` refuses with `not_exportable` unless the one selected node is a frame, and with `out_of_sync` while the app is halted (its view may be out of date, so nothing is exported until a new snapshot is loaded); a frame whose export is over the limit opens the dialog with the code `E_EXPORT_TOO_LARGE` in `ExportDialog::error` and no document. `Action::Png` (the PNG export, finding T13): `SetScale` refuses a scale that is not one of 0.5, 1, 2, 3 and 4 with `invalid_scale`; `Export` refuses with `out_of_sync` while the app is halted (and a drawing reported to an app that has halted since is dropped and refused the same way), `not_exportable` for a frame that is neither the target of the section nor the frame of the open dialog, and with the code of the plan when it is refused, which `AppState::export.png` also holds: `node_not_found` (the frame is gone or has no size), `too_large` (the image would be over 4096 by 4096 pixels; the plan names the size asked and the largest scale that fits) and `invalid_scale`. The shell's report of a drawing (`Wire::Drawn`) is checked before anything is delivered: a size that is not the plan's, bytes that cannot be a PNG, or a failed drawing that names no code is `render_failed`; an image over 4096 by 4096 pixels is `too_large`; a frame that is gone is `node_not_found`, and one that was moved, resized or restyled while the shell drew, or any edit that changes the planned rectangle, is `node_changed`; a delivery the sink refused keeps the sink's code (`unavailable` for a body that is not the server's). Nothing is delivered then, and the shell is told to drop the bytes. An agent's capture request (`Wire::Capture`) raises no event: it is answered with `Effect::FailCapture`, with `invalid_scale` (a scale that is not above 0, or over 4), `node_not_found`, `too_large` (over the request's pixel limit, which is at most 4096 by 4096 pixels whatever the request asks, or an image to upload over 4 MiB; an export of a person has no limit on bytes, only the 4096 by 4096 pixels), `stale_client` (the file did not reach `min_seq` in the request's time, or the app halted), `node_changed`, `busy` (8 captures are being made) or `render_failed`; the server turns a code it does not know into `render_failed`. The web client words the ones it knows without naming the server, because the app decided them before anything was sent.

A test in `crates/core/meldframe-history/tests/outbox_cap.rs` reads this table and fails if the rows differ from the codes, or if the section stops naming the app's `Event::Refused` and `outbox_full`.

| Code | Meaning and typical cause | What an agent should do next |
| --- | --- | --- |
| `E_OUTBOX_FULL` | The replica already holds as many ops as its cap (`Replica::max_pending`, 10,000 by default) that the server has not confirmed: the connection is down or the server is slow. `Replica::undo` and `redo` check it only when there is a step to take. In the app layer the same refusal is `Event::Refused` with the code `outbox_full`. | Do not send more. Wait for the connection to come back and the queue to drain (or reload after `Halted`), then send the command again. |
| `E_SNAPSHOT_BEHIND` | `Replica::resync` (the app's `Action::Reload`) was given a snapshot older than the events the replica already applied: loading it would go back. | Load the file again (a newer snapshot) and retry. |

## Asset codes

The `assets` feature crate (E2.5, ADR-0015) fails with these codes. `POST /v1/assets`, `GET /v1/assets` (the list) and `GET /v1/assets/{id}` answer them as `{"error": {"code", "message", "retryable"}}` with these statuses: `invalid` 400, `asset_too_large` 413, `asset_type_refused` 415, `asset_not_found` 404, `asset_corrupt` 422, `unavailable` 503. The routes also answer the codes of every route (`unauthenticated` 401, `rate_limited` 429), and `quota_storage` 413 when a new image does not fit the storage limit of the workspace (assets and ops count together), `bad_request` 400 when the body cannot be read, `request_timeout` 408 when an upload takes longer than a minute to arrive (retryable), and `unavailable` 503 when every upload place is taken (retryable). The `upload_asset` MCP tool answers the same codes as tool errors (`{"ok": false, "error": {"code", "message", "retryable"}}`), plus `forbidden` when the policy does not allow it, `invalid` when `data` is not base64 and `bad_request` when the arguments do not fit its input schema.

| Code | Meaning and typical cause | What a caller should do next |
| --- | --- | --- |
| `asset_type_refused` | The bytes are not a png, jpeg, webp or gif image; SVG is refused. | Convert the image to one of the four types. |
| `asset_too_large` | The upload is over 10 MiB. | Make the image smaller. |
| `asset_not_found` | No asset with this id in the caller's workspace (another workspace's asset is not found either). | Upload the image first and use the id the upload returned. |
| `invalid` | The upload is empty, an id is not a lowercase hex SHA-256, or a list query is wrong (`limit` is 0 or not a number, or `after` is not the `next` of the page before; a `limit` over 200 is not wrong, it is read as 200). | Send the bytes of the image, or the id the upload returned; fix the query. |
| `asset_corrupt` | The stored file no longer matches its id (changed on disk, or cut short by a crash). Not retryable as a read. | Upload the same image again: that writes the file anew. |
| `unavailable` | The disk failed. | Try again later; report it if it stays. |

## Variant codes

A variant of a frame (`meldframe-core` module `variant`, E5.4) fails with these codes before any command is sent: the copy is applied to a copy of the file first, so it is refused whole or applied whole. The app layer reports them as `Event::Refused` with its own codes (`not_found`, `not_a_frame`; a copy that does not fit is `limit`, or `invalid` when its place would be past the coordinate limit; a copy of more nodes than the queue of pending ops holds, 10,000, is `outbox_full` and never fits).

| Code | Meaning and typical cause | What to do next |
| --- | --- | --- |
| `E_NODE_NOT_FOUND` | No node with the id. | Use the id of a frame that exists. |
| `E_NOT_A_FRAME` | The node is not a frame; only a frame has a variant. | Pick the frame that holds the node. |
| the code of the command check (`E_TOO_MANY_NODES` and the like) | The copy would not fit the file. | Make room, or make a variant of a smaller frame. |

## Review and checkpoint codes

A revert of a batch is worked out in the app layer from the ops it has seen since it loaded the file, and a restore of a checkpoint from the file as the server had it at the checkpoint (`meldframe_history::revert`, E5.2 and E5.3, ADR-0023), before any command is sent, so a refusal changes nothing. The app layer words them as `Event::Refused` with its own codes (a queue too full for the commands is `outbox_full`, as above; a skipped part of a revert is not a refusal: it is listed in `Event::Reverted` (a variable command of the batch is listed with `what` `variable` and reason `not_applicable`, because a revert does not take variable changes back); a label of a checkpoint that is not fit, over 128 characters among the reasons, is `invalid`). The server has no wire code for them: what the commands do is judged by the gate like any edit of the person. A refused op is dropped and nothing files an approval request for it: a frame removal (Delete tier) in a revert or restore is refused, the frame stays empty until an approval path exists (E2.4), and `Event::OpRejected` carries the `node` of a refused removal.

| Code | Meaning and typical cause | What to do next |
| --- | --- | --- |
| `unknown_batch` | No confirmed op of that actor has a key `{prefix}:{n}` since the file was loaded (a reload starts the record again, and the app keeps the newest 2,000 to 2,255 ops). | Pick a batch from the list of recent batches; a batch from before the load cannot be reverted from here. |
| `batch_incomplete` | Some ops of the batch were folded into the base tree because the record outgrew its size, so a revert from the ops that are left would take back only the end of the batch. Nothing is sent. | The batch cannot be reverted from here; restore a checkpoint taken after it, or undo by hand. |
| `nothing_to_revert` | Every field of the batch was written by someone else since, or the nodes are gone. | Nothing to do: the batch no longer owns anything. |
| `log_mismatch` | The ops the app kept do not replay on its base tree, or a restore could not be worked out (the commands do not give the checkpoint's tree, such as a moved node whose order cannot be written back), or the server answered the file at another `seq` than the checkpoint has. | Load the file again (`Action::Reload`) and retry. |
| `unknown_checkpoint` | No checkpoint in the list the server last gave has that id (the text of its number), or it rolled out of the file's rows. | Use an id from `AppState.checkpoints`. |
| `nothing_to_restore` | The file is as the checkpoint has it. No row is asked for. | Nothing to do. |
| `forbidden` (checkpoints) | A restore, or Create checkpoint, where the list said the caller may not make a checkpoint (`AppState.can_create_checkpoint` is false: the actor is not one the server lists, or the deployment denies the call). The state route has the same gate. | Ask a person who may; the panel says it in words and disables the button. |
| `checkpoint_failed` | A revert or a restore asked the server for the row that goes first and it could not be made, or the shell gave up waiting for it (the app has no clock of its own: the deadline is the shell's client timeout, 15 s), or the page loaded the file again meanwhile. Nothing was sent. | Try again; the new request has a key of its own, so a row made by the first one costs one extra row. |
| `checkpoint_pending` | A revert or a restore is still waiting for its row or for the file at its checkpoint. One waits at a time. | Wait for it to finish. |
| `too_far` | The server will not replay the log to the checkpoint: more than 5,000 ops lie between it and the latest snapshot. Not retryable. | Restore a newer checkpoint, or undo by hand. |

The activity panel (`meldframe-app`, `activity.rs`, E5.1, ADR-0021) uses two of these and one more, all as `Event::Refused` with nothing changed: `unknown_batch` for a `SelectBatch` or a `SetBatchReview` of a batch the app does not hold (the rows are at most the newest 500 of a file, and a batch is held once an op or a header of it has arrived), and `no_batch_number` for a `SetBatchReview` of a row that has no header yet, so no number to put the state on. A refusal of the review route or a failed fetch is the front end's report, `Action::BatchRequestFailed { code }`, raised as `Event::Refused` with the code the front end gives (`forbidden` for an actor that is not a reviewer, `unavailable`, ...); the row is not touched.

| Code | Meaning and typical cause | What to do next |
| --- | --- | --- |
| `no_batch_number` | The row is built from ops alone: its header has not arrived (status `building`, or `headerless` after the heal gave up), so the server has no number for it and a review state cannot be set. | Wait for the header (the app asks for it), or open the tab again to fetch the page. |

A checkpoint is of the file as the server confirmed it: the person's own ops that are sent and not yet confirmed are not in it. A restore works out its commands against the person's view, pending ops included.

The checkpoint routes (the module `checkpoints` of `meldframe-http`, ADR-0023) answer in the shape of the transport codes below, with these codes besides `unauthenticated`, `rate_limited`, `too_large`, `bad_request` and `request_timeout`. `GET /v1/files/{file}/checkpoints` is open to any principal of the workspace and answers `{"checkpoints": [...], "canCreate": bool}`, newest `n` first (a file with none, or another workspace's file, is an empty list and not `not_found`). `POST` (a person's call: an actor the server lists, under the registry's `checkpoint_create`) and `GET .../{n}/state` (the registry's `checkpoint_state`) answer `forbidden` 403 first, for an actor that is not listed and for a denied policy, before anything else of the request is looked at. `invalid` 400 is a body with an unknown field, a `runStart` (the server's alone), a label with a control or hidden character, a line break, more than 128 characters or more than 4 combining marks in a row, a label on a kind that has none, an `about` that is not an actor or not on a revert, a `seq` above the head of the file, a file with no ops yet, a bad file name, or a checkpoint number that is not plain digits from 1. `checkpoint_full` 409 is a `manual` row over its share of the file (50) or over 20 of one actor (the automatic kinds roll their oldest row and are never refused). `key_reused` 409 is the key of an earlier request with another kind, `seq`, `about` or label; its error carries the first row's `n`. `not_found` 404 on the state route is a number the file does not have in the caller's workspace. `too_far` 422 is above. `unavailable` 503 is a store that cannot take the call (retryable). `internal` 500 on the state route is a log the server cannot work out (it does not replay, or it ends before the checkpoint): not retryable, with the detail in the server's log and none in the answer. The call log holds the actor, the tool, the file and the outcome, never a label or a number.

## Design review codes

The `design_review` tool (feature module `design-review`, E5.4; Change tier, with the list action a Read) fails with these codes, as `{"ok": false, "error": {"code", "message", "retryable"}}`. It also answers `forbidden` when the policy of the tier does not allow the call and `bad_request` for an argument that does not fit its schema (an unknown one, a workspace among them: the workspace comes from the token only), with the meaning they have above. A refused call changes nothing, so an agent can correct it and send it again, except `add`, which is not idempotent: after a timeout, list before adding again.

A test in `crates/features/design-review/design-review/tests/memory.rs` reads this table and fails if a row has no code or a code has no row.

| Code | Meaning and typical cause | What an agent should do next |
| --- | --- | --- |
| `invalid` | An argument is wrong: an `add` with no items, more than 20, or a text that is empty, over 500 characters or holds a control character other than a line break or a hidden character (a bidi mark such as U+202E, a zero-width character, U+2028 or U+2029, the byte order mark, the soft hyphen, a tag character); a `link` without `item` or `batch`, with item 0 (numbers start at 1), or with a batch key that is empty, over 100 characters or holds a control or hidden character; a `mark` with a status other than `open` or `addressed`; an argument the action does not take; a bad file name. | Fix the call as the message says. |
| `review_full` | A cap is reached; the message says which. The file already holds 200 items (an `add` that would pass 200 writes none of its items), the workspace already holds 2,000 items or 100 files with a list (a file need not exist in the design to have a list), or the item already links 20 batches. Not retryable. | Mark the items that are done and write fewer, broader items; use a file that already has a list; link the batch to another item, or stop linking more. |
| `review_item_not_found` | The file has no item with that number in your workspace (an item of another file or workspace is not found either). | List the file and use a number it shows. |
| `batch_not_found` | None of your `apply_commands` calls in this file used that idempotency key (a batch written by another actor is not yours to link). | Pass the `idempotencyKey` of your own call, and check it with `batch_status`. |
| `unavailable` | The store failed or the server is busy. Retryable. | Try again later; list first if the call was an `add`. |

## Capture codes

The `capture` tool (feature module `capture`, Read tier) fails with these codes. A client message in `render_failed` is cut to 200 bytes and stripped of every hidden character (a control character, a bidi mark, a zero-width character and the rest of the set above), keeping an emoji. A `nodeId` or file name that holds a hidden character is refused as `invalid` before any editor is asked. The strings are shared with the
transport codes above where the name is the same (`timeout`, `too_large`, `invalid`); here they describe the
capture, not the HTTP call. A capture changes nothing, so an agent can always try again.

A test in `crates/features/capture/capture/tests/registration.rs` reads this table and fails if the table and
`capture::CODES` differ.

| Code | Meaning and typical cause | What an agent should do next |
| --- | --- | --- |
| `no_file_selected` | The session is bound to no file and the call named none. | Select a file for the session first, then capture. |
| `room_mismatch` | The call named a file other than the one bound to the session. A capture always uses the bound file. | Capture the bound file, or change the session's file first. |
| `no_capable_client` | No editor that can capture has the bound file open. Returned at once, nothing is waited for. | Ask the person to open the file in the editor, then try again. |
| `invalid` | The request is malformed: a scale not above 0 and at most 4, or a request id that is already pending. | Fix the call as the message says. |
| `timeout` | The editor did not answer before the deadline. | Try again; check that the editor tab is open and visible. |
| `too_large` | The image is over the size limit, or the editor refused to render it that large. | Capture a smaller node or use a lower scale. |
| `node_not_found` | The editor has no node with that id (removed, or not synced yet). | Read the file again and use an id that exists. |
| `stale_client` | The editor had not yet caught up to the file's latest change. | Try again in a moment. |
| `render_failed` | The editor could not render, or sent something that is not a PNG. | Try again; if it repeats, report it. |
| `client_disconnected` | The editor closed before it answered. | Try again once the file is open in an editor. |
| `busy` | Too many captures are pending (in all, for the workspace, for you, or on one editor), the editor was refused as one too many for its workspace, or the file could not be read just now. Retryable. | Wait a moment, then try again. |
| `forbidden` | The policy for the capture tool does not allow the call, or the file is not yours to read. | Do not retry the same call; ask the owner to change the policy. |

## Export codes

`export_frame` (E4.1, `docs/adr/0019-*`) answers a tool error with one of these before it builds anything that is returned. The call log records the code of a failed call as its outcome. Calls refused for the arguments or the policy use the codes of the MCP surface (`invalid`, `bad_request`, `forbidden`, `unavailable`).

| Code | Meaning and typical cause | What to do next |
| --- | --- | --- |
| `E_NODE_NOT_FOUND` | No node with the `frame` id in the file of your workspace. | Read the tree with `get_tree` and use the id of a frame that exists. |
| `E_NOT_A_FRAME` | The node is not a frame; only a frame is exported. | Export the frame that holds the node. |
| `E_EXPORT_TOO_LARGE` | The HTML and the stylesheet together (or, for the Export variables dialog, the text of all variables) would be over 256 KiB. Nothing is returned. | Export a smaller frame, such as one section of the page (for the variables of a file, there is no smaller export: remove variables you do not need). |

## Variables import codes

`import_tokens` (E3.4, `docs/adr/0020-*`) answers a tool error with this code before it writes anything. The commands it writes are checked as `apply_commands` checks them, so a refused part carries the codes of the variable commands (`E_DUPLICATE_ID` when the file already holds what the text defines, `E_VARIABLE_NOT_FOUND` or `E_COLLECTION_NOT_FOUND` for a part sent before the one it depends on). What the import leaves out of the text is not an error: it is listed in the `report` of the answer. Calls refused for the arguments or the policy use the codes of the MCP surface (`invalid`, `bad_request`, `forbidden`, `unavailable`).

| Code | Meaning and typical cause | What to do next |
| --- | --- | --- |
| `E_IMPORT_TOO_LARGE` | The `css` text is over 256 KiB. Nothing is read or written. | Send the style sheet in parts, or only the files that hold the variables (the theme, the root rule). |
| `E_IMPORT_TOO_MANY` | The Import variables dialog of the editor (not the tool) was given text of more than 50 variables (at most 52 commands, inside a budget of 55). The browser sends one request for each op and the server's burst is 60, so a longer import could be rolled back after it was reported done. Nothing is applied; the result carries the count the reader made, which stops at 5,000 variables, so for a longer text it is a lower bound. | Use the agent tool `import_tokens`, which reads the same CSS in atomic parts, or split the text. |

## HTML import codes

`import_html` (E4.4, `docs/import-html.md`, ADR-0024) answers a tool error with one of these codes before it writes anything. The commands it writes are checked as `apply_commands` checks them, so a refused import also carries the codes of the first table (`E_PARENT_NOT_FOUND`, `E_PARENT_NOT_FRAME`, `E_TOO_LONG` for a text over 20,000 characters, `E_TOO_DEEP`, `E_TOO_MANY_NODES`) with the `index` of the command and the `source` element it came from, and the gate's codes (`forbidden`, `quota_ops_per_minute`, `batch_too_large`). `E_IMPORT_HTML_UNSUPPORTED` lists the properties under `error.unsupported`. A call with a bad argument is `invalid` or `bad_request`, as in the other tools.

| Code | Meaning and typical cause | What to do next |
| --- | --- | --- |
| `E_IMPORT_HTML_TOO_LARGE` | `html` and `css` together are over 256 KiB, counted in bytes. Nothing is read or written. | Send one section of the page at a time, and only the CSS that section needs. |
| `E_IMPORT_HTML_TOO_MANY_ELEMENTS` | The HTML makes more than 5,000 elements. Nothing is read further. | Send one section at a time, each under the `parentId` of the frame it belongs in. |
| `E_IMPORT_HTML_EMPTY` | No element makes a node: the text is empty, plain text, only scripts or styles, or every element is `display: none`. | Send the markup of the section, not its text, and check that the elements are shown. |
| `E_IMPORT_HTML_TOO_MANY` | The import would write more than 100 commands (one for each node). The message says how many nodes the text makes. Nothing is written. | Send one section at a time, each under the `parentId` of the frame it belongs in. |
| `E_IMPORT_HTML_UNSUPPORTED` | `strict` is true and at least one property was not carried (line-height, grid, a font other than Inter, a transform, and the like). Nothing is written; the properties are listed. | Send it without `strict` to import what can be read, or change the HTML or the CSS. |

## Activity codes

The store of batch headers (feature module `activity`, E5.1, ADR-0021) fails with these codes. They are the store's: a header that cannot be written never fails the tool call that wrote the ops (the call still writes and answers `batch: null`), so `activity_full` does not reach an agent over MCP; it is logged and counted by the server. The routes of the activity panel word them for a person.

| Code | Meaning and typical cause | What to do next |
| --- | --- | --- |
| `invalid` | A name, a count, a time or a page size does not fit its rule (an actor over 128 bytes, a key prefix over 100 characters, a page of 0 or over 100), or a header is written for a file that has no ops yet (Postgres). | Fix the input. |
| `activity_full` | A cap is reached; the message says which: 2,000 batch headers of one actor in a file, 20,000 in a file, or 200,000 in a workspace. A new header is refused, an update of an existing one never is. Not retryable. | The batch is listed without a number, a note or a review; nothing to retry. |
| `not_found` | The file has no batch with that number in your workspace. | List the file and use a number it shows. |
| `unavailable` | The store failed. Retryable. | Try again later. |

The list route, `GET /v1/files/{file}/batches` (ADR-0021), answers with the transport codes and one of its own reasons for `invalid` 400: a `before`, `after` or `limit` that is not a whole number, a `limit` outside 1 to 100, a query string that does not parse, or a bad file name. A file with no batches, and a file name of another workspace, is an empty list and never `not_found`, so one is not told from the other. The review route is described under the transport codes above.

The MCP tool `get_batches` (a Read; it is not listed, and a call to it is an unknown tool, unless the registry's policy for it is Auto) fails as a tool error with `invalid` (a bad file name, a `limit` outside 1 to 50, an `actor` that is not a valid actor), `bad_request` (arguments that do not fit its input schema, such as an unknown field) or `unavailable` (retryable). A batch whose actor, key prefix, tool or reviewer name holds a control or hidden character is left out of the answer and counted in `withheld`.

The checkpoint requests are reported as `Action::CheckpointRequestFailed { request, code }` (the request is a list, a post with its key or a state with its number, so the app knows which failed), with the code of the answer under the same rule, `not_found` for a 404 that has no error body (a server that keeps no checkpoints), and `unavailable` when the request did not get through. The web link reports a refused or failed fetch or review as `Action::BatchRequestFailed { code }` with the code of the answer when it is a snake_case word of at most 64 characters (`forbidden`, `not_found`, `invalid`, `rate_limited`), and `unavailable` when the request did not get through or the answer holds no usable code. The panel has words for each of these and for the app layer's refusals (`unknown_batch`, `no_batch_number`, and the review and checkpoint codes above); a refusal it has no words for is left to the page's toast.

## Sign in (ADR-0022, slice 11b)

The sign-in routes of `meldframe-http-oidc` (`GET` and `POST /v1/auth/login`, `GET /v1/auth/callback`) are opened by a
person's browser, so a sign-in that fails is not a JSON error: it is a `303` to `/?login_error=<code>`, with one of the
eight codes below and nothing else in the address (no provider text, no subject, no detail). The page words each code.
The codes are closed, never change meaning and are never reused; the login cookie is cleared on every one of them.

| `login_error` | Meaning and typical cause | What the person should do next |
| --- | --- | --- |
| `cancelled` | The person said no at the provider (`access_denied`). | Start again when ready. |
| `expired` | The attempt is gone or too old: no login cookie, no record (it was used, or it never was), or ten minutes passed. A callback that is replayed is this too. | Start again. |
| `state` | The `state` of the response is not the one that was sent, is missing, repeated, over 512 bytes, or the query does not decode or is over 4 KiB. | Start again from the page; a link someone else sent is the likely cause. |
| `issuer` | The response names another issuer, repeats `iss`, or has none where one is required (the provider says it sends one, or `require_iss` is set). | Start again; if it repeats, tell the operator. |
| `exchange` | The provider refused the code, or `code` or `error` was missing, repeated or over its bound. | Start again. |
| `token` | The ID token broke a rule (signature, issuer, audience, expiry, nonce, type). | Start again; if it repeats, tell the operator. |
| `signup_closed` | The person is not admitted: sign-up is closed and the subject is not listed, the number of people is at its cap, or the person is disabled. The auth log tells the three apart (`signup_closed`, `people_full`, `person_disabled`); the person is told one word. | Ask the owner to allow the account. |
| `unavailable` | The provider, the store or the source of randomness could not answer, or the callback took over 10 seconds. Retryable. | Try again in a moment. |

A refusal that is not about the sign-in itself is the JSON error of the transport, with the same shape and codes as the
table of transport codes: `origin_not_allowed` (403: the `POST` of the login did not come from the page of this server),
`rate_limited` (429 with `Retry-After`: 10 logins and 20 callbacks a minute for one client address, and 10 logins begun in
the 10 minutes of an attempt), `too_large` (413: these routes take no body; a `Content-Length` over 1 KiB, one that does
not parse, two, or a `Transfer-Encoding` is refused before anything is read) and `method_not_allowed` (405 with `Allow`:
a `HEAD`, which a link prefetch sends, never reaches either route).

### Session (ADR-0022, slice 11b, part 2)

`GET /v1/session` answers `200` with `{"workspace", "actor", "tiers"}` (`SessionInfo` of `meldframe-protocol`; `tiers` are
`read`, `change` and `delete`, in that order, for the ones the session holds) for the session cookie of the request, and
nothing else: an `Authorization` header is not read. It has no `Origin` rule (a `GET` that changes nothing) and no CORS
header. The errors are the JSON error of the transport: `unauthenticated` (401: no session cookie, or one that is no
session, ended, idle past 8 hours or past its absolute 24 hours; a cookie the server does not know is cleared with
`Max-Age=0`, one it knows and refuses is cleared too), `unavailable` (503, retryable: the store cannot say whether the
cookie is a session; the cookie is kept, so a good session survives an outage), `rate_limited` (429 with `Retry-After`: 120
a minute for one client address; a refused call is not counted), `too_large` (413) and `method_not_allowed` (405 with
`Allow: GET`: `HEAD` included). Every answer says `Cache-Control: no-store`.

## Sign out and back-channel logout (ADR-0022, slice 12)

Two routes of `meldframe-http-oidc` end sessions. Neither is a page navigation, so both answer in the JSON shape of the
transport (`{"error": {"code", "message", "retryable"}}`) with `Cache-Control: no-store`, and neither repeats a word of the
provider, a subject, a session or a token.

`POST /v1/session/logout` is the person's own sign-out, from the page of this server (the rule of `origin_not_allowed`),
by the session cookie. An empty body ends this session; `{"all": true}` (one member, a boolean, `application/json`, at
most 64 bytes) ends every session of the person, and `{"all": false}` is the empty body. It answers `204` and clears
the cookie, also when the cookie was missing or the session was over already (a sign-out that finds nothing to end has
done what it was asked). The codes:

| Code | Status | Meaning | What to do |
| --- | --- | --- | --- |
| `unauthenticated` | 401 | `{"all": true}` with no live session: the person to sign out everywhere is not known. The cookie sent, if any, is cleared. | Sign in again. |
| `unavailable` | 503, retryable | The store could not answer; nothing was ended and the cookie stays. | Send the same request again. |
| `unsupported_media_type` | 415 | A body that is not `application/json` (a `charset` other than UTF-8 is refused too). | Send JSON. |
| `bad_request` | 400 | The body is not one JSON object with the one member `all`, a boolean (a repeated member, another member, a number, a string and trailing text are refused). | Send `{"all": true}` or no body. |
| `too_large` | 413 | A body over 64 bytes, a length that does not parse, two lengths or a `Transfer-Encoding`, refused before the body is read. | Send the small body. |
| `request_timeout` | 408, retryable | The body took too long to arrive. | Send it again. |
| `origin_not_allowed`, `rate_limited` | 403, 429 | As for the sign-in routes; 30 sign-outs a minute for one client address. | As there. |

`POST /v1/auth/backchannel-logout` is the provider's call (OpenID Connect Back-Channel Logout 1.0): a form body of exactly
the one field `logout_token` (`application/x-www-form-urlencoded`, ASCII, at most 8 KiB and 256 bytes of form), judged by
the token alone and not by a cookie or an origin. It answers `200` with no body for a first delivery, for a replay (the
first delivery ended what it named) and for a full replay set (the token is genuine and fresh, so the sessions end and the
refusal is only logged: failing toward sign-out). The codes:

| Code | Status | Meaning | What to do |
| --- | --- | --- | --- |
| `invalid_logout_token` | 400 | The token broke a rule of `meldframe-oidc` (signature, issuer, audience, type, events, life, `sub` and `sid`) or its `jti` is expired or too far ahead for the replay set. Nothing was ended. The auth log has `refused_<rule>`. | Provider side: send a good token. |
| `unavailable` | 503, retryable | The provider's keys could not be fetched or the store could not end the sessions. The token is forgotten, so the retry is a first delivery and not a replay. | The provider retries. |
| `unsupported_media_type` | 415 | The body is not a form. | Send `application/x-www-form-urlencoded`. |
| `bad_request`, `too_large`, `request_timeout`, `rate_limited` | 400, 413, 408, 429 | A body that is not exactly `logout_token=<ascii>`, over the bound, too slow, or more than 60 calls a minute from one client address. | As above. |

The auth log (`auth_events`, ADR-0022) gets one row for each of these, with no address, token, email or name: kind
`sign_out`, with the code `signed_out` (this session), `signed_out_everywhere` (all of them), `signed_out_for_login`
(the `POST` of the login ended the browser's session), `replaced_by_sign_in` (a new sign-in replaced the browser's
session) or `person_disabled` (`admin disable-person`); kind `back_channel_end`, with the code `ended` (sessions ended),
`no_session` (a good token that named no live session), `replayed`, `ended_replay_set_full` or `refused_<rule>`. The
rows of a replay and of a refusal are written at most 100 an hour in all, because a caller costs nothing to repeat them;
the others are as many as the person or the provider causes. The `admin` commands write `grant_revoked` rows with the
code `person_disabled` and print their own words on the standard output and error (exit 2 for a bad command line or
setup, 1 for a failure).
## Access codes

The access screens of the app layer (ADR-0022, slice 18; `meldframe-app-access`) refuse a press before anything is sent, as `Event::Refused { code }`, and the screens keep a `code` of a read or a decision that failed. A code from the server (`forbidden`, `person_required`, the transport codes above) is kept as the server said it when it is a short snake_case word, and `unavailable` otherwise: a body that is not JSON of the server's shape, a proxy's page and a status the app does not know all read as `unavailable`. A `401` is not a code: it is signed out.

| Code | Meaning and typical cause | What to do next |
| --- | --- | --- |
| `not_signed_in` | The press needs a signed in person and the sign-in session is unknown, signed out or unavailable. | Check the session, or sign in. |
| `invalid_id` | A grant or approval id does not have the shape the server makes (a prefix and 20 base32 characters, or `apr_` and 32 lower case hex characters). | Use the id of a row that is shown. |
| `not_found` | No row of that id is on the screen (the list was read again, or the approval went at its time). | Read the list again. |
| `busy` | The row has a decision out that is not answered. | Wait for the answer; the row has no buttons until then. |
| `not_allowed` | The row has no such button in its state (for example Approve on an active grant, or a tier picked on a grant that cannot be approved). | Press a button the row shows. |
| `invalid` | The step is not allowed by a rule: Read cannot be left out of a cap. | Leave Read in. |
| `expired` | The approval is past its time (15 minutes after the request); the row is taken off the screen. | Nothing: the agent asks again if it still needs the change. |

## File list codes (ADR-0029)

The file list is `GET` and `POST /v1/files`, `PATCH` and `DELETE /v1/files/{file}` and the MCP tools `list_files` (Read),
`create_file` and `rename_file` (Change) and `delete_file` (Delete); the module is the cargo feature `files` of `apps/server`.
Every route answers `Cache-Control: no-store` and in the shape of the transport codes above; the workspace is the credential's,
so another workspace's file is `not_found`, never `forbidden`. A person's request from the page takes the session cookie and the
`Origin` rule of every write; an agent's takes its bearer token, and its tier must hold the tool's (`forbidden` 403 otherwise).
Besides `unauthenticated`, `rate_limited`, `too_large` (a body over 4,096 bytes), `bad_request` (a body that is not a JSON
object), `unsupported_media_type` (415: a write whose `Content-Type` is not exactly one `application/json`, a `charset` or another
case of the type being allowed), `quota_ops_per_minute` (a create or a rename counts as one call in the workspace's minute, like an op,
and is refused with this code and 429 when the minute is full; a delete does not count) and `request_timeout`, these codes:

| Code | Status | Meaning and typical cause | What an agent should do next |
| --- | --- | --- | --- |
| `invalid` | 400 | A file id that is empty, over 128 bytes or has a slash, a control or a hidden character; a title that is blank, over 128 characters or 512 bytes, or has a control character, a line break, a hidden character or a long run of combining marks (refused and never cleaned); a `limit` that is not 1 to 100 or not plain digits; a cursor the server did not give; a query member that is not `limit` or `after`; a body with a member that is not listed, or a `PATCH` with no `title` member (send `{"title": null}` to clear it). | Fix the input named in the message and send it again. |
| `not_found` | 404 | The workspace has no such file: a rename or a delete of an id that was never made, was deleted, or belongs to another workspace. A caller whose policy for the delete is `Deny` gets `forbidden` instead, whether or not the file exists. | List the files again. |
| `file_exists` | 409 | `POST /v1/files` or `create_file` named a file that is there already, whether it was made by this call or by its first op. The title of the refused call was not kept. | Use another id, or leave `file` out and let the server pick one. |
| `files_full` | 409 | The workspace holds 500 files (see the gate refusal codes): `POST /v1/files`, `create_file` and the first op on a new id are refused (the first op costs the rate and the storage nothing, and leaves no empty file: a file is made by the first op that is accepted). | Delete a file, or write to one that exists. |
| `unavailable` | 503 | The store cannot take the call (retryable). | Try again later. |

A delete of a file is final: its ops, snapshots, batch headers with their notes, checkpoints and critique list go with it, the
storage its ops took is given back to the workspace's quota, and the workspace's assets stay. An agent's delete is the approval
path of the Delete tier (`approval_required`, `approval_denied`, `approval_expired`, listed above; the approval's `kind` is
`remove_file`); an agent whose cap lacks the Delete tier is `forbidden` and opens no approval, whether or not the file exists, and a delete of an id the workspace
does not have is `not_found` before any approval is opened. The approval is spent when the delete begins and given back if the
store fails (`unavailable`), so the same call can be sent again. A delete denies every open approval for that file of any actor
(a retry of the same call meets `approval_denied` for twice the approval's time and never the old approval), so a file made again under the id is not hit by what was asked or approved for the old one. A person's delete is made at once. The call log has one entry for
each create, rename and delete, with the tool `create_file`, `rename_file` or `delete_file`, the file and the outcome, never a title.

A file that is deleted ends its live sockets: `GET /v1/live/{file}` sends one last frame, `{"type": "fileDeleted", "room": <file>}`,
and closes with code 4404 (in the range the protocol leaves to applications) and the reason `file_deleted`. The close is final for
that file's stream: a client should not subscribe to the same file again by itself but read the file list (a rule the page implements in
slice 2 of ADR-0029; the server does not enforce it, and a client that reconnects anyway is protected by the floor below). A write to the
same id afterwards makes a new, empty file whose ops are numbered from above the old file's last number (the old head plus two for
the first op: the number after the head is skipped, so the old head is never a number of the new file). A request to replay from a
number of the old file, on `GET /v1/live/{file}?after=` or `GET /v1/files/{file}/changes?after=` (a number below that floor), is not answered with ops: it
gets the `resync` marker with `afterSeq` the floor and `latestSeq` the head (`changes` answers the same marker and no op), and an `ifSeq` taken
from the old file conflicts. A socket of another file, or of another workspace's file of the same id, is not told. `/v1/ws` has no stream
and is not told: its next write to the id makes the new file.

### The file list page (ADR-0029, slice 2)

The file list page of the app layer (`meldframe-app-files`) refuses a press before anything is sent, as `Event::Refused { code }`, and keeps
the code of the last refusal or failed read for the page (`AppState::files.refusal` and `.error`). A code from the server (the table above
and the transport codes) is kept as the server said it when it is a short snake_case word, and `unavailable` otherwise; a `401` is not a
code: it is signed out and clears the page's rows. The page words each code itself (`files-ui-rune`, `words.rs`) and never shows the
server's sentence.

| Code | Meaning and typical cause | What to do next |
| --- | --- | --- |
| `invalid` | The title is refused before it is sent: blank titles are cleared, but one over 128 characters or 512 bytes, or with a control, line break or hidden character, is not trimmed or cleaned. | Type a shorter title on one line. |
| `not_found` | No row of that id is on the page (the list was read again, or the server says the file is not there). | Read the list again. |
| `busy` | The row has a request out that is not answered, or a create is out. | Wait for the answer. |
| `not_allowed` | The step is not possible now: Hide with no editor to go back to, or a file that is gone. | Open a file from the list. |

The editor says that the file it holds is gone from two places: the live socket closed with code 4404 or the frame `fileDeleted` ("This
file was deleted."; the connection stops for good and nothing subscribes again after a 4404 that was heard), and a file that was made again under the same id while
the client held it, which the app layer finds from the `resync` marker above its replica ("This file changed under you; its history
restarted."; the replica follows the new file by its own rule: it is also what a file deleted with ops says on the polling fallback,
which carries a marker and no close). Both show the list. A limit, not hidden: both ways need the server to remember that the file existed, which it does only for a file that had ops
(its floor). A file open with no ops yet (just made with Create and Open, or a bookmarked `?file=` of a name that was deleted) whose name
is then deleted leaves no floor, so no 4404 and no marker: `GET /v1/files/{id}` for it is a `404`, which is an empty file, and the next
edit makes the name again. A name that never had an op is legitimately empty (its first op creates it), so the server cannot tell the
two apart and the page does not say that such a file is gone. On the polling fallback a file deleted with ops arrives as the marker, so
the page says what it can know, that the file changed under the person and its history restarted, and not that it was deleted. On the
bar root (`?root=bar`) the file list is not drawn, so a deleted or replaced file shows nothing there.
