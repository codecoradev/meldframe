# shellcheck shell=sh disable=SC2154,SC2034
# principal-mint.sh (sourced by selftest.sh; it shares `here` and `fail`): a clean tree, each violation, the
# places that are allowed, and a mutant of the script for each rule that must make a case fail.
pm_script="$here/principal-mint.sh"
pm=$(mktemp -d)

# A tree as the repository will have it once meldframe-auth exists, with nothing wrong in it.
pm_base() { # dir
  d=$1
  mkdir -p "$d/crates/core/meldframe-principal/src" "$d/crates/core/meldframe-principal/tests" \
    "$d/crates/core/meldframe-auth/src" "$d/crates/core/meldframe-host/src" "$d/apps/server/src" \
    "$d/apps/server/tests" "$d/crates/core/meldframe-x/src" "$d/frontends/rune/crates/os/y/src"
  printf '[package]\nname = "meldframe-principal"\n\n[features]\nmint = []\ntest-support = ["mint"]\n\n[dependencies]\nmeldframe-module = { path = "../meldframe-module" }\n\n[dev-dependencies]\nmeldframe-principal = { path = ".", features = ["test-support"] }\n' \
    > "$d/crates/core/meldframe-principal/Cargo.toml"
  printf 'pub fn __mint_person() {}\n' > "$d/crates/core/meldframe-principal/src/lib.rs"
  printf 'fn t() { Principal::person("a", "b"); Principal::__mint_person("a", "b"); }\n' > "$d/crates/core/meldframe-principal/tests/p.rs"
  printf '[package]\nname = "meldframe-auth"\n\n[dependencies]\n# features = ["mint"] is for meldframe-auth alone\nmeldframe-principal = { path = "../meldframe-principal", features = ["mint"] }\n' \
    > "$d/crates/core/meldframe-auth/Cargo.toml"
  printf 'fn ok() { Principal::__mint_person("a", "b") }\n' > "$d/crates/core/meldframe-auth/src/lib.rs"
  printf '[package]\nname = "meldframe-host"\n\n[dependencies]\nmeldframe-principal = { path = "../meldframe-principal" }\n' \
    > "$d/crates/core/meldframe-host/Cargo.toml"
  printf 'pub use meldframe_principal::Principal;\n/// Not Principal::person, and not __mint_person.\n    // Principal::person("a", "b") in a comment\n' > "$d/crates/core/meldframe-host/src/lib.rs"
  printf '[package]\nname = "meldframe-server"\n\n[dev-dependencies]\nmeldframe-principal = { path = "../../crates/core/meldframe-principal", features = ["test-support"] }\n' \
    > "$d/apps/server/Cargo.toml"
  printf 'fn t() { let p = meldframe_principal::Principal::person("a", "b"); }\n' > "$d/apps/server/tests/a.rs"
  printf '[package]\nname = "x"\n\n[dependencies]\nmeldframe-principal-extra = { path = "../p", features = ["mint"] }\nserde = { version = "1", features = ["mint"] }\n' \
    > "$d/crates/core/meldframe-x/Cargo.toml"
  printf 'fn t() { Principal::person("a", "b"); }\n' > "$d/crates/core/meldframe-x/src/a_test.rs"
  printf '[package]\nname = "y"\n' > "$d/frontends/rune/crates/os/y/Cargo.toml"
}

# pm_case <label> <want: clean|reject> <path of the file to write> <content (printf format)> [<want a report line to contain>]
# A mutant runs only the cases whose label holds PM_ONLY (the rule it breaks) and stops at the first that fails: one case
# that notices is all a mutant needs, and the whole list for each of 27 mutants is what made this test slow.
pm_case() {
  if [ -n "$PM_QUIET" ] && [ "$pm_bad" -gt 0 ]; then return 0; fi
  case $1 in *"$PM_ONLY"*) ;; *) return 0 ;; esac
  rm -rf "$pm/t"; cp -R "$pm/base" "$pm/t"
  if [ -n "$3" ]; then mkdir -p "$pm/t/$(dirname "$3")"; printf "$4" > "$pm/t/$3"; fi
  pmout=$(sh "$PM_SCRIPT" "$pm/t" 2>&1); pmrc=$?
  pm_judge "$1" "$2" "${5:-}"
}

# pm_tool <label> <tool>: the tree is clean and the tool is broken (a script that fails): the answer must not be clean.
pm_tool() {
  if [ -n "$PM_QUIET" ] && [ "$pm_bad" -gt 0 ]; then return 0; fi
  case $1 in *"$PM_ONLY"*) ;; *) return 0 ;; esac
  rm -rf "$pm/t" "$pm/bin"; cp -R "$pm/base" "$pm/t"; mkdir "$pm/bin"
  printf '#!/bin/sh\nexit 2\n' > "$pm/bin/$2"; chmod +x "$pm/bin/$2"
  pmout=$(PATH="$pm/bin:$PATH" sh "$PM_SCRIPT" "$pm/t" 2>&1); pmrc=$?
  pm_judge "$1" fail "principal-mint:"
}

# pm_judge <label> <want: clean|reject|fail> <text the output must contain>: fail is exit 2 with a message.
pm_judge() {
  if [ -z "$pmout" ] && [ "$pmrc" -eq 0 ]; then got=clean
  elif [ -n "$pmout" ] && [ "$pmrc" -eq 1 ]; then got=reject
  elif [ -n "$pmout" ] && [ "$pmrc" -eq 2 ]; then got=fail
  else got="odd (exit $pmrc)"; fi
  if [ "$got" = "$2" ] && { [ -z "$3" ] || printf '%s\n' "$pmout" | grep -qF -- "$3"; }; then
    pm_ok=$((pm_ok + 1)); [ -n "$PM_QUIET" ] || echo "pass  principal-mint: $1"
  else
    pm_bad=$((pm_bad + 1)); [ -n "$PM_QUIET" ] || { echo "FAIL  principal-mint: $1 (wanted $2${3:+ with $3}, got $got)"; printf '%s\n' "$pmout" | sed 's/^/      /'; }
  fi
}

# All the cases, run against the script named in PM_SCRIPT.
pm_cases() {
  # Clean.
  pm_case "the tree as it should be" clean "" ""
  pm_case "a call in a comment line" clean crates/core/meldframe-host/src/c.rs '    /// Principal::person("a", "b")\n// __mint_person\n'
  pm_case "a call in a file named *_test.rs" clean crates/core/meldframe-host/src/p_test.rs 'fn t() { Principal::person("a", "b"); }\n'
  pm_case "a call in a tests directory of another crate" clean crates/core/meldframe-host/tests/p.rs 'fn t() { Principal::person("a", "b"); }\n'
  pm_case "a call by meldframe-auth" clean crates/core/meldframe-auth/src/more.rs 'fn t() { Principal::__mint_person("a", "b"); }\n'
  pm_case "a call in a file of the principal crate" clean crates/core/meldframe-principal/src/more.rs 'fn t() { Self::__mint_person("a", "b"); }\n'
  pm_case "a function named person of another type" clean crates/core/meldframe-host/src/p.rs 'fn t() { People::person("a"); Principal::persona(); Principal::new("a", "b"); }\n'
  pm_case "test-support in a dev-dependency (a table form)" clean crates/core/meldframe-host/Cargo.toml '[package]\nname = "h"\n[dev-dependencies.meldframe-principal]\npath = "../p"\nfeatures = ["test-support"]\n'
  pm_case "test-support in a dev-dependency (several lines)" clean crates/core/meldframe-host/Cargo.toml '[dev-dependencies]\nmeldframe-principal = { path = "../p", features = [\n  "test-support",\n] }\n'
  pm_case "test-support in a target dev-dependency" clean crates/core/meldframe-host/Cargo.toml "[target.'cfg(unix)'.dev-dependencies]\nmeldframe-principal = { path = \"../p\", features = [\"test-support\"] }\n"
  pm_case "mint in a dev-dependency of a test crate" clean crates/core/meldframe-host/Cargo.toml '[dev-dependencies]\nmeldframe-principal = { path = "../p", features = ["mint"] }\n'
  pm_case "no feature at all" clean crates/core/meldframe-host/Cargo.toml '[dependencies]\nmeldframe-principal = { path = "../p", default-features = false }\n'
  pm_case "a comment names the feature" clean crates/core/meldframe-host/Cargo.toml '[dependencies]\nmeldframe-principal = { path = "../p" } # features = ["mint"]\n'
  pm_case "a violation under target is not read" clean target/debug/x/Cargo.toml '[dependencies]\nmeldframe-principal = { path = "../p", features = ["mint"] }\n'
  pm_case "a call under target is not read" clean target/debug/x/a.rs 'fn t() { Principal::__mint_person("a", "b"); }\n'
  # Call sites.
  pm_case "__mint_person in another crate" reject crates/core/meldframe-host/src/c.rs 'fn t() { Principal::__mint_person("a", "b"); }\n' 'crates/core/meldframe-host/src/c.rs:1:'
  pm_case "Principal::person in another crate" reject apps/server/src/c.rs 'fn t() { meldframe_principal::Principal::person("a", "b"); }\n' 'apps/server/src/c.rs:1:'
  pm_case "Principal :: person over spaces" reject apps/server/src/c.rs 'fn t() { Principal :: person("a", "b"); }\n' 'apps/server/src/c.rs:1:'
  pm_case "<Principal>::person" reject apps/server/src/c.rs 'fn t() { <Principal>::person("a", "b"); }\n' 'apps/server/src/c.rs:1:'
  pm_case "an import of __mint_person under another name" reject crates/core/meldframe-host/src/c.rs 'use meldframe_principal::Principal;\nuse x::__mint_person as p;\n' 'c.rs:2:'
  pm_case "an alias of Principal" reject crates/core/meldframe-host/src/c.rs 'use meldframe_principal::Principal as P;\n' 'alias of `Principal`'
  pm_case "a call after a comment on the same line" reject apps/server/src/c.rs 'fn t() { Principal::person("a", "b"); } // fine\n' 'apps/server/src/c.rs:1:'
  pm_case "a crate whose name starts with meldframe-auth" reject crates/core/meldframe-auth-extra/src/lib.rs 'fn t() { Principal::__mint_person("a", "b"); }\n' 'meldframe-auth-extra'
  pm_case "a directory that only ends in tests" reject crates/core/meldframe-host/src/attests/a.rs 'fn t() { Principal::person("a", "b"); }\n' 'attests'
  pm_case "a file that only ends in test.rs" reject crates/core/meldframe-host/src/contest.rs 'fn t() { Principal::person("a", "b"); }\n' 'contest.rs'
  pm_case "a call in the Rune workspace" reject frontends/rune/crates/os/y/src/lib.rs 'fn t() { Principal::__mint_person("a", "b"); }\n' 'frontends/rune/'
  # Feature graph.
  pm_case "mint in a dependency of the server" reject apps/server/Cargo.toml '[dependencies]\nmeldframe-principal = { path = "../../p", features = ["mint"] }\n' 'apps/server/Cargo.toml:2:'
  pm_case "mint in a dev-dependency of the server" reject apps/server/Cargo.toml '[dev-dependencies]\nmeldframe-principal = { path = "../../p", features = ["mint"] }\n' 'apps/server never enables'
  pm_case "mint in a dependency of another crate" reject crates/core/meldframe-host/Cargo.toml '[dependencies]\nmeldframe-principal = { path = "../p", features = ["mint"] }\n' 'meldframe-host/Cargo.toml:2:'
  pm_case "test-support in a dependency" reject crates/core/meldframe-host/Cargo.toml '[dependencies]\nmeldframe-principal = { path = "../p", features = ["test-support"] }\n' 'meldframe-host/Cargo.toml:2:'
  pm_case "test-support in a build-dependency" reject crates/core/meldframe-host/Cargo.toml '[build-dependencies]\nmeldframe-principal = { path = "../p", features = ["test-support"] }\n' 'meldframe-host/Cargo.toml:2:'
  pm_case "test-support in a target dependency" reject crates/core/meldframe-host/Cargo.toml "[target.'cfg(unix)'.dependencies]\nmeldframe-principal = { path = \"../p\", features = [\"test-support\"] }\n" 'meldframe-host/Cargo.toml:2:'
  pm_case "test-support in a dependency table" reject crates/core/meldframe-host/Cargo.toml '[dependencies.meldframe-principal]\npath = "../p"\nfeatures = ["test-support"]\n' 'meldframe-host/Cargo.toml:3:'
  pm_case "test-support as a dotted key" reject crates/core/meldframe-host/Cargo.toml '[dependencies]\nmeldframe-principal.path = "../p"\nmeldframe-principal.features = ["test-support"]\n' 'meldframe-host/Cargo.toml:3:'
  pm_case "test-support in an array over several lines" reject crates/core/meldframe-host/Cargo.toml '[dependencies]\nmeldframe-principal = { path = "../p", features = [\n  "mint",\n  "test-support",\n] }\n' 'meldframe-host/Cargo.toml:4:'
  pm_case "mint in a workspace dependency" reject Cargo.toml '[workspace.dependencies]\nmeldframe-principal = { path = "crates/core/meldframe-principal", features = ["mint"] }\n' 'Cargo.toml:2:'
  pm_case "mint in a Rune workspace crate" reject frontends/rune/crates/os/y/Cargo.toml '[dependencies]\nmeldframe-principal = { path = "../p", features = ["mint"] }\n' 'frontends/rune/crates/os/y/Cargo.toml:2:'
  pm_case "a feature that forwards mint" reject crates/core/meldframe-host/Cargo.toml '[features]\nloud = ["meldframe-principal/mint"]\n' 'meldframe-host/Cargo.toml:2:'
  pm_case "a feature that forwards test-support, optional" reject crates/core/meldframe-host/Cargo.toml '[features]\nloud = [\n  "x",\n  "meldframe-principal?/test-support",\n]\n' 'meldframe-host/Cargo.toml:4:'
  pm_case "test-support in a dependency of meldframe-auth" reject crates/core/meldframe-auth/Cargo.toml '[dependencies]\nmeldframe-principal = { path = "../p", features = ["mint", "test-support"] }\n' 'test-support'
  pm_case "a dependency renamed" reject crates/core/meldframe-host/Cargo.toml '[dependencies]\nsneaky = { package = "meldframe-principal", path = "../p", features = ["mint"] }\n' 'renamed'
  # Narrower: __mint_person is not for tests, and a tests directory is a crate's own.
  pm_case "__mint_person in a tests directory of another crate" reject apps/server/tests/b.rs 'fn t() { Principal::__mint_person("a", "b"); }\n' 'apps/server/tests/b.rs:1:'
  pm_case "__mint_person in a file named *_test.rs" reject crates/core/meldframe-host/src/p_test.rs 'fn t() { Principal::__mint_person("a", "b"); }\n' 'p_test.rs:1:'
  pm_case "Principal::person in a src/tests directory" reject apps/server/src/tests/x.rs 'fn t() { Principal::person("a", "b"); }\n' 'apps/server/src/tests/x.rs:1:'
  pm_case "Principal::person in a tests directory with no crate root" reject crates/core/meldframe-host/src/tests/x.rs 'fn t() { Principal::person("a", "b"); }\n' 'meldframe-host/src/tests/x.rs:1:'
  pm_case "Principal::person in a tests/ui directory of a crate" clean crates/core/meldframe-host/tests/ui/a.rs 'fn t() { Principal::person("a", "b"); }\n'
  pm_case "Principal::person in the tests of a Rune crate" clean frontends/rune/crates/os/y/tests/a.rs 'fn t() { Principal::person("a", "b"); }\n'
  # The features of meldframe-principal.
  pm_case "features written another way" clean crates/core/meldframe-principal/Cargo.toml '[features]\nmint = [ ]\ntest-support = [\n  "mint",\n]\n\n[dependencies]\nmeldframe-module = { path = "../m", optional = false }\n'
  pm_case "a default feature" reject crates/core/meldframe-principal/Cargo.toml '[features]\nmint = []\ntest-support = ["mint"]\ndefault = ["mint"]\n' 'meldframe-principal/Cargo.toml:4:'
  pm_case "another feature" reject crates/core/meldframe-principal/Cargo.toml '[features]\nmint = []\ntest-support = ["mint"]\nloud = []\n' 'meldframe-principal/Cargo.toml:4:'
  pm_case "test-support that forwards to more" reject crates/core/meldframe-principal/Cargo.toml '[features]\nmint = []\ntest-support = ["mint", "x"]\n' 'meldframe-principal/Cargo.toml:3:'
  pm_case "mint that forwards" reject crates/core/meldframe-principal/Cargo.toml '[features]\nmint = ["test-support"]\ntest-support = ["mint"]\n' 'meldframe-principal/Cargo.toml:2:'
  pm_case "an optional dependency" reject crates/core/meldframe-principal/Cargo.toml '[features]\nmint = []\ntest-support = ["mint"]\n[dependencies]\nserde = { version = "1", optional = true }\n' 'meldframe-principal/Cargo.toml:5:'
  pm_case "another crate may have a default feature" clean crates/core/meldframe-host/Cargo.toml '[features]\ndefault = ["x"]\nx = []\n'
  # Command lines.
  pm_case "a workflow with --features meldframe-principal/mint" reject .github/workflows/x.yml 'jobs:\n  a:\n    steps:\n      - run: cargo test --features meldframe-principal/mint\n' '.github/workflows/x.yml:4:'
  pm_case "a justfile with a list of features" reject justfile 'check:\n    cargo build --features "a,meldframe-principal/test-support"\n' 'justfile:2:'
  pm_case "a script with -F and an optional dependency" reject scripts/t.sh 'cargo test -F meldframe-principal?/mint\n' 'scripts/t.sh:1:'
  pm_case "a commented command line" clean scripts/t.sh '# cargo test --features meldframe-principal/mint\n'
  pm_case "a note in docs" clean docs/x.md 'cargo test --features meldframe-principal/mint\n'
  # A broken tool is not a clean run.
  pm_tool "grep that fails" grep
  pm_tool "awk that fails" awk
  pm_tool "find that fails" find
}

pm_base "$pm/base"
pm_ok=0; pm_bad=0; PM_SCRIPT=$pm_script; PM_QUIET=; PM_ONLY=
pm_cases
if [ "$pm_bad" -ne 0 ]; then fail=1; else echo "pass  principal-mint: $pm_ok cases behave"; fi

# A mutant of the script for each rule: the cases must notice (a mutant that makes no case fail means the cases do
# not cover the rule, and a mutant that is not applied tests nothing).
pm_mutant() { # label, sed expression, a part of the label of the case that must notice
  sed "$2" "$pm_script" > "$pm/mutant.sh"
  if cmp -s "$pm_script" "$pm/mutant.sh"; then echo "FAIL  principal-mint mutant: $1 did not apply"; fail=1; return; fi
  pm_ok=0; pm_bad=0
  PM_SCRIPT="$pm/mutant.sh"; PM_QUIET=1; PM_ONLY=$3
  pm_cases
  PM_SCRIPT=$pm_script; PM_QUIET=; PM_ONLY=
  if [ "$pm_bad" -gt 0 ]; then echo "pass  principal-mint mutant: $1 fails $pm_bad cases"; else echo "FAIL  principal-mint mutant: $1 passes every case"; fail=1; fi
}
pm_mutant "the call-site rule off" 's/^rule_calls$/:/' '__mint_person in another crate'
pm_mutant "the manifest rule off" 's/^rule_manifests$/:/' 'mint in a dependency of the server'
pm_mutant "the command line rule off" 's/^rule_cmdline$/:/' 'a workflow with'
pm_mutant "every test file allowed" 's#^        in_tests "$file" && continue#        continue#' 'Principal::person in another crate'
pm_mutant "the tests directories not allowed" 's#^        in_tests "$file" && continue#        :#' 'a call in a tests directory of another crate'
pm_mutant "any tests directory allowed" 's#\[ -f "\${p:-.}/Cargo.toml" \] && return 0#return 0#' 'Principal::person in a src/tests directory'
pm_mutant "__mint_person allowed in tests" 's#\*__mint_person\*) msg=#*__mint_person*) in_tests "$file" \&\& continue; msg=#' '__mint_person in a tests directory'
pm_mutant "*_test.rs files not allowed" 's#^          \*_test.rs) continue ;;#          NOTHING) continue ;;#' 'a call in a file named *_test.rs'
pm_mutant "meldframe-auth not allowed to call" 's# | crates/core/meldframe-auth/\*) continue#) continue#' 'a call by meldframe-auth'
pm_mutant "comments read as code" 's#^      //\*) continue ;;#      NOTHING) continue ;;#' 'a call in a comment line'
pm_mutant "the alias rule off" "s#|Principal\[\[:space:\]\]+as\[\[:space:\]\]'#'#" 'an alias of Principal'
pm_mutant "a dev-dependency judged like a dependency" 's/  if (udev) return/  if (0) return/' 'test-support in a dev-dependency (a table form)'
pm_mutant "a dependency judged like a dev-dependency" 's/udev = dev;/udev = 1;/' 'test-support in a dependency'
pm_mutant "test-support not judged" 's/^  if (hastest)$/  if (0)/' 'test-support in a dependency'
pm_mutant "mint allowed anywhere" 's#hasmint && path != "crates/core/meldframe-auth/Cargo.toml"#0#' 'mint in a dependency of another crate'
pm_mutant "mint allowed in the server" 's#hasmint && path == "apps/server/Cargo.toml"#0#' 'mint in a dev-dependency of the server'
pm_mutant "the features of meldframe-principal not judged" 's/^  strict()$/  0/' 'a default feature'
pm_mutant "features entries not read" 's/else if (h == "features") mode = "features"/else if (h == "features") mode = "other"/' 'a feature that forwards mint'
pm_mutant "tables of a dependency not read" 's#{ mode = "named"; begin("named", 0, h) }#{ mode = "other" }#' 'test-support in a dependency table'
pm_mutant "arrays over several lines not followed" 's/^  depth += bal(t)$/  depth += 0/' 'test-support in an array'
pm_mutant "the rename not refused" 's#package\[ \\t\]\*=#package-x[ \\t]*=#' 'a dependency renamed'
pm_mutant "the Rune workspace not read" 's#-name target -o#-name target -o -name frontends -o#' 'a call in the Rune workspace'
pm_mutant "a failing grep passes" 's/ || die "grep failed"//' 'grep that fails'
pm_mutant "a failing awk passes" 's/ || die "awk failed"//' 'awk that fails'
pm_mutant "a failing find passes" 's/ || die "find failed"//' 'find that fails'
rm -rf "$pm"
