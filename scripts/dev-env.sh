#!/usr/bin/env bash
# The identity of the development server, sourced by scripts/dev.sh and read by its tests (`just dev`).
#
# A development token has no sign-in cookie to say what it is, so the configuration does: the actors listed in
# MELDFRAME_REVIEWERS are the tokens that are people (ADR-0022, slice 14), and every other development token is an
# agent. The editor of `just dev` and `just web` opens as the dev actor, so the dev actor is listed: it is then a
# person, who may accept or flag a batch (ADR-0021) and make a checkpoint (ADR-0023), and an agent may not. A list in
# .env is kept after it. An agent that shares the editor's token shares this person, so give an agent a token of its own
# with an actor that is not listed (docs/quickstart-agent.md).

DEV_WORKSPACE=ws_dev
DEV_ACTOR=agent:dev

# dev_export_identity takes the token as its one argument and exports MELDFRAME_DEV_TOKENS (an entry of that token, the
# workspace and the actor of the seed) and MELDFRAME_REVIEWERS with the dev actor first. The token goes through the
# environment, never through argv.
dev_export_identity() {
  export MELDFRAME_DEV_TOKENS="$1:$DEV_WORKSPACE:$DEV_ACTOR"
  export MELDFRAME_REVIEWERS="$DEV_ACTOR${MELDFRAME_REVIEWERS:+,$MELDFRAME_REVIEWERS}"
}
