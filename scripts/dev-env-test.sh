#!/usr/bin/env bash
# Checks the identity that scripts/dev.sh gives the development server (ADR-0022, slice 14): the dev actor is listed in
# MELDFRAME_REVIEWERS, so the editor of `just dev` is a person, a list already in the environment is kept after it, and
# the token entry has the workspace and the actor of the seed. It sources scripts/dev-env.sh, the file dev.sh sources
# for those two lines, in a clean environment and starts nothing. The token here is made up; it is never printed on
# its own. `apps/server/tests/dev_script.rs` starts the real server binary with what this file makes. Run by `just check`.
set -u
cd "$(dirname "$0")/.."
fail=0
token=mf_dev_0123456789abcdef0123456789abcdef

# expect DESCRIPTION WANT-REVIEWERS [ENV...]: the value of MELDFRAME_REVIEWERS after dev_export_identity.
expect_reviewers() {
  local desc=$1 want=$2
  shift 2
  local got
  got=$(env -i PATH="$PATH" "$@" bash -c '. scripts/dev-env.sh; dev_export_identity "$1"; printf %s "$MELDFRAME_REVIEWERS"' _ "$token")
  if [ "$got" = "$want" ]; then echo "pass  $desc"; else echo "FAIL  $desc (wanted '$want', got '$got')"; fail=1; fi
}

expect_reviewers "unset: the dev actor alone" "agent:dev"
expect_reviewers "empty: the dev actor alone, with no stray comma" "agent:dev" MELDFRAME_REVIEWERS=
expect_reviewers "a list from .env is kept after the dev actor" "agent:dev,person:ada" MELDFRAME_REVIEWERS=person:ada
expect_reviewers "several are kept in order" "agent:dev,person:ada,person:bea" MELDFRAME_REVIEWERS=person:ada,person:bea
expect_reviewers "an entry with a space is kept as written (the server trims it)" "agent:dev, person:ada" "MELDFRAME_REVIEWERS= person:ada"

# The token entry: token, workspace and actor of the seed, the actor with its colon.
entry=$(env -i PATH="$PATH" bash -c '. scripts/dev-env.sh; dev_export_identity "$1"; printf %s "$MELDFRAME_DEV_TOKENS"' _ "$token")
if [ "$entry" = "$token:ws_dev:agent:dev" ]; then echo "pass  the token entry is token:ws_dev:agent:dev"; else echo "FAIL  the token entry has the wrong shape"; fail=1; fi

# The dev actor of the entry is the actor that the list names, so the one token of `just dev` is a person.
actor=${entry#"$token:ws_dev:"}
listed=$(env -i PATH="$PATH" bash -c '. scripts/dev-env.sh; dev_export_identity "$1"; printf %s "$MELDFRAME_REVIEWERS"' _ "$token")
case ",$listed," in
  *",$actor,"*) echo "pass  the actor of the token is listed" ;;
  *) echo "FAIL  the actor of the token ($actor) is not in the list ($listed)"; fail=1 ;;
esac

# The token goes through the environment, never through argv: dev.sh passes it to nothing but `exec cargo run`.
if grep -nE '^\s*[^#]*(cargo run|curl)[^#]*\$\(cat \.dev-token\)' scripts/dev.sh | grep -v 'export' | grep -q 'cargo run'; then
  echo "FAIL  scripts/dev.sh puts the token in the arguments of cargo run"; fail=1
else
  echo "pass  scripts/dev.sh does not put the token in the arguments of cargo run"
fi

# dev.sh uses the file, so the lines under test are the lines that run.
if grep -q '^\. scripts/dev-env.sh$' scripts/dev.sh && grep -q 'dev_export_identity "\$(cat .dev-token)"' scripts/dev.sh; then
  echo "pass  scripts/dev.sh sources scripts/dev-env.sh and calls dev_export_identity"
else
  echo "FAIL  scripts/dev.sh does not use scripts/dev-env.sh"; fail=1
fi
if grep -q 'MELDFRAME_REVIEWERS=' scripts/dev.sh; then
  echo "FAIL  scripts/dev.sh sets MELDFRAME_REVIEWERS itself again"; fail=1
else
  echo "pass  scripts/dev.sh leaves MELDFRAME_REVIEWERS to scripts/dev-env.sh"
fi

exit "$fail"
