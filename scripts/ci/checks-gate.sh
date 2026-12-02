#!/bin/sh
# The `checks` gate of ci.yml (and its Gitea copy): did every sub-job that had to run succeed? Reads the results of the
# jobs it needs from the environment (CHANGES, MAIN, RULES, LINT, TEST, WEB; each is success, failure, cancelled or skipped,
# and MAIN is the `main` output of the `changes` job) and exits 1 on the first problem it prints. A skipped job is a pass only
# when `changes` succeeded and said MAIN=false; any other value of MAIN, including an empty one, fails, so a `changes` job
# that printed nothing cannot turn the whole pull request green. Tested by selftest.sh.
failed=0
if [ "${CHANGES:-}" != "success" ]; then failed=1; echo "::error::changes finished with: ${CHANGES:-nothing}"; fi
# The rules always run.
if [ "${RULES:-}" != "success" ]; then failed=1; echo "::error::checks-rules finished with: ${RULES:-nothing}"; fi
for pair in "checks-lint:${LINT:-}" "checks-test:${TEST:-}" "checks-web:${WEB:-}"; do
  name=${pair%%:*}
  result=${pair#*:}
  if [ "$result" = "success" ]; then continue; fi
  if [ "$result" = "skipped" ] && [ "${CHANGES:-}" = "success" ] && [ "${MAIN:-}" = "false" ]; then continue; fi
  failed=1
  echo "::error::$name finished with: ${result:-nothing}"
done
exit "$failed"
