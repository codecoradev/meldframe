#!/bin/sh
# Usage: pr-body.sh <file> or pr-body.sh - (stdin). Exit 0 when the pull request description has
# the four required sections (What, Why, Changes, Testing) as level-2 headings, each with text
# under it; 1 otherwise. It also prints a `::warning::` (never an error, exit status unchanged) when no line of the
# description matches `^[-* ]*Cora \(agent, local\):`, the line `Cora (agent, local): <verdict>` of the Testing section
# that records the local Cora agent review CONTRIBUTING.md requires. The match is case sensitive, a line in a code
# block counts, and a template comment (`<!-- ... -->`, one line or several) does not, so the hint of the template is
# not the line. Tested by selftest.sh.
set -eu
src="${1:--}"
if [ "$src" = "-" ]; then text=$(cat); else text=$(cat "$src"); fi
if ! printf '%s\n' "$text" | tr -d '\r' | awk '
    {
      line = $0
      if (in_comment) {
        i = index(line, "-->")
        if (i == 0) next
        line = substr(line, i + 3); in_comment = 0
      }
      gsub(/<!--.*-->/, "", line)
      i = index(line, "<!--")
      if (i > 0) { line = substr(line, 1, i - 1); in_comment = 1 }
      print line
    }' | grep -Eq '^[-* ]*Cora \(agent, local\):'; then
  echo "::warning::The description has no line 'Cora (agent, local): <verdict>' (the local Cora agent review on the whole diff, CONTRIBUTING.md). Put it in Testing when you open the pull request: editing the description afterwards restarts CI. Today this is a warning; it will become an error once the open pull requests have the line."
fi
missing=""
for section in What Why Changes Testing; do
  # The section body is the text between its heading and the next level-2 heading (or the end).
  # Comment lines of the template (<!-- ... -->) do not count as content.
  body=$(printf '%s\n' "$text" | tr -d '\r' | awk -v s="$section" '
    /^##[ \t]+/ {
      h = $0; sub(/^##[ \t]+/, "", h); sub(/[ \t]+$/, "", h)
      on = (tolower(h) == tolower(s)); next
    }
    on { print }
  ' | sed -e 's/<!--.*-->//g' | tr -d '[:space:]')
  if ! printf '%s\n' "$text" | tr -d '\r' | grep -Eiq "^##[[:space:]]+$section[[:space:]]*\$"; then
    missing="$missing $section(heading)"
  elif [ -z "$body" ]; then
    missing="$missing $section(empty)"
  fi
done
if [ -n "$missing" ]; then
  echo "::error::The pull request description needs the sections ## What, ## Why, ## Changes and ## Testing, each with text. Problem:$missing"
  exit 1
fi
echo "ok: What, Why, Changes and Testing are present"
