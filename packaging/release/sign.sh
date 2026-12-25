#!/usr/bin/env bash
# Signs the list of files in a release, with nothing but openssl. It runs beside the
# signing key, so it must never build or run anything else.
#
#   sign.sh check <source>          UPDATE_SIGNING_KEY belongs to a key in <source>
#   sign.sh sign <source> <file>    writes <file>.sig, and checks it with that key
#
# <source> is the file that has PUBLIC_KEYS in it: crates/update/src/lib.rs.
set -euo pipefail
umask 077
what="${1:-}" source="${2:-}"
[[ "$what" == check && $# -eq 2 || "$what" == sign && $# -eq 3 ]] || {
  echo "usage: sign.sh check <source> | sign <source> <file>" >&2
  exit 2
}
if [[ -z "${UPDATE_SIGNING_KEY:-}" ]]; then
  echo "UPDATE_SIGNING_KEY is not set. See docs/RELEASING.md" >&2
  exit 1
fi
work="$(mktemp -d)"
trap 'rm -rf -- "${work:?}"' EXIT

# The key is 32 bytes in base64. openssl wants them wrapped: RFC 8410, section 7.
{
  printf '\x30\x2e\x02\x01\x00\x30\x05\x06\x03\x2b\x65\x70\x04\x22\x04\x20'
  printf '%s' "$UPDATE_SIGNING_KEY" | tr -d '[:space:]' | base64 -d
} >"$work/key" 2>/dev/null || true
unset UPDATE_SIGNING_KEY
if [[ "$(wc -c <"$work/key")" -ne 48 ]]; then
  echo "The signing key cannot be read" >&2
  exit 1
fi
public="$(openssl pkey -inform DER -in "$work/key" -pubout -outform DER | tail -c 32 | base64)"

# Everything in quotes between `PUBLIC_KEYS` and the end of that statement.
trusted="$(sed -n '/^pub const PUBLIC_KEYS:/,/;$/p' "$source" | grep -oE '"[A-Za-z0-9+/]{43}="' | tr -d '"' || true)"
known=
while IFS= read -r key; do
  [[ -n "$key" && "$key" == "$public" ]] && known=$key
done <<<"$trusted"
if [[ -z "$known" ]]; then
  echo "The signing key does not belong to a key in $source" >&2
  exit 1
fi
echo "The signing key is one the app trusts."
[[ "$what" == sign ]] || exit 0

file=$3
openssl pkeyutl -sign -rawin -keyform DER -inkey "$work/key" -in "$file" -out "$work/signature"
# With the key from the source, as the app has it, rather than with the one that signed.
{
  printf '\x30\x2a\x30\x05\x06\x03\x2b\x65\x70\x03\x21\x00'
  printf '%s' "$known" | base64 -d
} >"$work/public"
openssl pkeyutl -verify -rawin -pubin -keyform DER -inkey "$work/public" -in "$file" -sigfile "$work/signature"
base64 -w 0 "$work/signature" >"$file.sig"
echo >>"$file.sig"
