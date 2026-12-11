#!/usr/bin/env python3
"""Makes the live file the default of a copy of the page's boot.js (MELDFRAME_WEB_LIVE_DEFAULT=1 of build.sh).

The page opens the standalone scene file unless the query says `live=1` (web/boot.js, which the smoke, the CSP check and the
development server rely on). A deployment that serves the editor from the server's own origin wants the opposite: `/` is the
sign-in gate and the editor, and `?live=0` is the way to the scene. This rewrites the one line that decides it, in the copy
that build.sh made, and stops with a message and exit status 1 when that line is not there exactly once, so an edit of
boot.js cannot drop the default without the build saying so.

Usage: live-default.py <boot.js of the build folder>
"""
import sys

BEFORE = "const live = params.get('live') === '1';"
AFTER = "const live = params.get('live') !== '0';"


def rewrite(text):
    """The text with the live check turned round; ValueError when the line to rewrite is not there exactly once."""
    found = text.count(BEFORE)
    if found != 1:
        raise ValueError(f"expected the line `{BEFORE}` once, found it {found} times")
    return text.replace(BEFORE, AFTER)


def main(argv):
    if len(argv) != 2:
        print("usage: live-default.py <boot.js>", file=sys.stderr)
        return 2
    path = argv[1]
    try:
        with open(path, encoding="utf-8") as f:
            text = f.read()
        out = rewrite(text)
    except (OSError, ValueError) as error:
        print(f"live-default.py: {path}: {error}", file=sys.stderr)
        return 1
    with open(path, "w", encoding="utf-8") as f:
        f.write(out)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
