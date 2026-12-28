#!/bin/sh
# Test .gitleaks.toml's ferrospot-api-key rule (#183, NFR-13). Makes a fresh
# random key at run time in a temporary directory outside the checkout (no key
# is ever committed), writes one file per case and scans each one with the
# rule set. A positive case must give exactly one ferrospot-api-key finding,
# a negative case none.
#
# Usage: scripts/gitleaks-rule-test.sh [config]   (default: .gitleaks.toml)
# Env: GITLEAKS_IMAGE=<image>  run gitleaks from that image (CI's pinned one)
#      ENGINE=docker|podman    container engine for GITLEAKS_IMAGE
#      without GITLEAKS_IMAGE the gitleaks binary on PATH is used.
# Exit status 1 if any case fails.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
config=$(cd "$(dirname "${1:-$root/.gitleaks.toml}")" && pwd)/$(basename "${1:-.gitleaks.toml}")
[ -f "$config" ] || { echo "no config at $config" >&2; exit 2; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/cases" "$work/out"
cp "$config" "$work/gitleaks.toml"
# The image runs as its own non-root user: let it read the cases and write
# the reports (the key is a throwaway made for this run).
chmod 755 "$work" "$work/cases"
chmod 777 "$work/out"

# A key in the documented shape: fsp_<8 hex keyid>_<43 base64url secret>.
keyid=$(od -An -N4 -tx1 /dev/urandom | tr -d ' \n')
secret=$(head -c 32 /dev/urandom | base64 | tr '+/' '-_' | tr -d '=\n')
key="fsp_${keyid}_${secret}"
[ ${#secret} -eq 43 ] || { echo "bad generated secret length ${#secret}" >&2; exit 2; }

# case <name> <want> <content>: printf %s writes the content as given, so a
# case without a trailing newline ends the file right after the key.
case_file() {
	printf '%s' "$3" >"$work/cases/$1.txt"
	echo "$1 $2" >>"$work/want"
}
nl='
'
case_file bare 1 "$key$nl"
case_file json-escaped-newline 1 "{\"log\":\"created key:\\n$key\\n\"}$nl"
case_file json-escaped-tab 1 "{\"log\":\"key\\t$key\"}$nl"
case_file end-of-file-no-newline 1 "token = $key"
case_file after-underscore 1 "API_$key$nl"
case_file after-letter 1 "x$key$nl"
case_file session-cookie 0 "Cookie: fsp_session=abc$nl"
case_file keyid-only 0 "key fsp_${keyid} revoked$nl"
case_file short-secret 0 "fsp_${keyid}_short$nl"

scan() { # scan <case name>
	if [ -n "${GITLEAKS_IMAGE:-}" ]; then
		engine=${ENGINE:-$(command -v docker >/dev/null 2>&1 && echo docker || echo podman)}
		"$engine" run --rm -v "$work:/w" "$GITLEAKS_IMAGE" \
			dir --no-banner --redact --exit-code 0 --config /w/gitleaks.toml \
			--report-format json --report-path "/w/out/$1.json" "/w/cases/$1.txt"
	else
		gitleaks dir --no-banner --redact --exit-code 0 --config "$work/gitleaks.toml" \
			--report-format json --report-path "$work/out/$1.json" "$work/cases/$1.txt"
	fi
}

failures=0
while read -r name want; do
	scan "$name" >"$work/out/$name.log" 2>&1 || {
		echo "FAIL: $name: gitleaks did not run" >&2
		sed 's/^/  /' "$work/out/$name.log" >&2
		failures=$((failures + 1))
		continue
	}
	got=$(grep -o '"RuleID": *"ferrospot-api-key"' "$work/out/$name.json" | wc -l | tr -d ' ')
	if [ "$got" -eq "$want" ]; then
		echo "ok: $name ($got finding(s))"
	else
		echo "FAIL: $name: want $want ferrospot-api-key finding(s), got $got" >&2
		failures=$((failures + 1))
	fi
done <"$work/want"

[ "$failures" -eq 0 ] || { echo "$failures case(s) failed" >&2; exit 1; }
echo "all $(wc -l <"$work/want" | tr -d ' ') cases passed"
