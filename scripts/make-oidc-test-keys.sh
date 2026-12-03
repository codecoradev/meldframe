#!/usr/bin/env bash
# Makes the fixed RSA test keys of crates/core/meldframe-oidc/tests/fixtures (ADR-0022, slice 5a). Run once and commit the
# result; a test never generates a key (an RSA key in a debug build takes seconds). The keys are TEST FIXTURES: they
# secure nothing, no server or provider has them, and they are never used outside the tests of `meldframe-oidc` and the
# tool crate `meldframe-fake-idp` (key-a and key-b, which it signs with). Each file starts with a
# banner that says so, for a person and for a secret scanner that reads the file.
#   key-a.pem  2048 bits   the key the tests sign with
#   key-b.pem  2048 bits   a second key (another signer; a rotation)
#   key-c.pem  4096 bits   the largest size the verifier takes
# The keys that the verifier must refuse (1,024 bits, 8,192 bits and the sizes next to the limits) are made in the
# tests from a number of the right length: a modulus that is refused is never signed with.
set -eu
out="${1:-$(dirname "$0")/../crates/core/meldframe-oidc/tests/fixtures}"
mkdir -p "$out"
for spec in a:2048 b:2048 c:4096; do
  name="${spec%%:*}"
  bits="${spec##*:}"
  file="$out/key-$name.pem"
  {
    echo "TEST FIXTURE ONLY. NOT A SECRET. This ${bits}-bit RSA key was made by scripts/make-oidc-test-keys.sh for the"
    echo "tests of meldframe-oidc and for the fake identity provider meldframe-fake-idp (a tool crate that signs with key-a and key-b)."
    echo "It protects nothing, no deployment uses it and it must never be used outside those tests and that fake."
    openssl genpkey -algorithm RSA -pkeyopt "rsa_keygen_bits:${bits}" 2>/dev/null
  } > "$file"
  echo "wrote $file"
done
