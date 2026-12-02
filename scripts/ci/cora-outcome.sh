#!/bin/sh
# What did a run of the Cora review action amount to? Two commands, both tested by selftest.sh and used by cora-review.yml.
#
#   cora-outcome.sh classify <step-outcome> [sarif-file]
#     <step-outcome> is the `outcome` of the review step (success, failure, cancelled or skipped); the file is the result
#     file of the action (default cora-results.sarif). Prints `class=<pass|verdict-fail|no-verdict>`:
#       verdict-fail  the file is a complete SARIF with a result of level error, or the step failed although the file is a
#                     complete SARIF with none: the review reached a verdict that blocks, or failed after it did. It is never
#                     retried.
#       pass          the step succeeded and the file is a complete SARIF that is not the action's fallback and has no error.
#       no-verdict    anything else: no file, an empty or unreadable file (the action opens it before it runs, so a run that
#                     died has an empty one), a file without a run, a step that did not succeed with no complete file, or the
#                     fallback the action writes when the model could not be reached ("Cora AI review could not complete",
#                     one warning result, and a step that still succeeds). No verdict means the review did not happen.
#     The classes are the only thing that decides a retry, so an unknown input is no-verdict, and the retry and the end of
#     the job are decided from these three words alone.
#
#   cora-outcome.sh final <reuse> <class-of-attempt-1> <class-of-attempt-2>
#     Exit 0 only when the review is settled as a pass: <reuse> is `true` (the cache held the verdict of an identical diff),
#     or attempt 1 is `pass`, or attempt 1 is `no-verdict` or empty and attempt 2 is `pass`. A `verdict-fail` of attempt 1
#     ends the job as failed whatever attempt 2 says (it is not started, but the rule does not depend on that), and two runs
#     without a verdict fail the job: a review that did not happen is not a pass.
cmd="${1:-}"
case "$cmd" in
  classify)
    outcome="${2:-}"
    file="${3:-cora-results.sarif}"
    class=no-verdict
    # A step that failed with a clean, complete result (a failed Code Scanning upload, say) is verdict-fail: red, never
    # retried and never cached.
    if [ -f "$file" ] && [ ! -L "$file" ] && [ -s "$file" ]; then
      # -I: isolated mode, nothing in the working directory can be imported. A file that is not what it should be answers `bad`.
      shape=$(python3 -I - "$file" <<'PY' 2>/dev/null || echo bad
import json, sys
try:
    data = json.load(open(sys.argv[1]))
    runs = data["runs"]
    if not isinstance(runs, list) or not runs or not isinstance(runs[0], dict):
        print("bad"); sys.exit(0)
    results = runs[0].get("results", [])
    if not isinstance(results, list) or not all(isinstance(r, dict) for r in results):
        print("bad"); sys.exit(0)
    if any(r.get("level") == "error" for r in results):
        print("error"); sys.exit(0)
    if len(results) == 1:
        msg = results[0].get("message", {})
        text = msg.get("text", "") if isinstance(msg, dict) else ""
        if isinstance(text, str) and "could not complete" in text.lower():
            print("fallback"); sys.exit(0)
    print("ok")
except Exception:
    print("bad")
PY
)
      case "$shape" in
        error) class=verdict-fail ;;
        ok)
          case "$outcome" in
            success) class=pass ;;
            failure) class=verdict-fail ;;
          esac ;;
        *) class=no-verdict ;;
      esac
    fi
    echo "class=$class"
    ;;
  final)
    reuse="${2:-}"; c1="${3:-}"; c2="${4:-}"
    if [ "$reuse" = "true" ]; then echo "The verdict of an identical diff was reused."; exit 0; fi
    case "$c1" in
      pass) echo "Cora reviewed the diff: no blocking finding."; exit 0 ;;
      verdict-fail) echo "::error::Cora found blocking findings (see the findings above)."; exit 1 ;;
    esac
    case "$c2" in
      pass) echo "Cora reviewed the diff on the second attempt: no blocking finding."; exit 0 ;;
      verdict-fail) echo "::error::Cora found blocking findings on the second attempt (see the findings above)."; exit 1 ;;
    esac
    echo "::error::Cora Review reached no verdict in two attempts (the model or the action failed, or only the fallback result came back). Model unavailable: re-run the job or ask an admin to merge through the bypass. A review that did not happen is not a pass."
    exit 1
    ;;
  *)
    echo "usage: cora-outcome.sh classify <step-outcome> [sarif-file] | final <reuse> <class1> <class2>" >&2
    exit 2
    ;;
esac
