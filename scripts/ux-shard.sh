#!/bin/sh
# The UX suite's split across CI runners (#911): ci.yml runs shard 1 to 4 on
# four runners, each with its own instances (scripts/ux-test.sh), still one
# test at a time.
#
# The shards go by file name, so a new e2e file joins one without an edit
# here, and files keep their alphabetical order inside a shard. The cuts
# follow measured time, not test count (Playwright's own --shard counts
# tests, which put all of perf.e2e.ts and a quarter of the rest in one
# shard). perf.e2e.ts, about 7.5 of the suite's 20 minutes, is split in two
# by test title: its settings sub-pages run in shard 3, the rest in shard 2.
# scroll.e2e.ts needs a long Activity list (#718), so it runs in shard 2
# after perf's minutes of simulator traffic, as it did in the single job.
#
#   1  a* to d*                        a11y, duck, ...    about 4.7 min
#   2  p*, q*, r*, sc*  without perf's settings pages     about 4.5 min
#   3  e* to o*  and perf's settings pages                about 5.3 min
#   4  s* (not sc*), t* to z*                             about 5.5 min
#
# Usage: scripts/ux-shard.sh <image> <n> [playwright test arguments...]
#                                          run shard n (1-4) with ux-test.sh
#        scripts/ux-shard.sh --list <n>    list shard n's tests
#        scripts/ux-shard.sh --check       prove every test is in exactly one
#                                          shard (needs web/node_modules)
# Env: PLAYWRIGHT, the command that lists tests (default: web/'s Playwright);
#      ENGINE and the rest as for ux-test.sh.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
total=4
playwright=${PLAYWRIGHT:-node node_modules/@playwright/test/cli.js}

usage() {
	echo "Usage: $0 <image> <n> [playwright test arguments...] | --list <n> | --check   (n = 1 to $total)" >&2
	exit 2
}

# Playwright matches file filters against the file's path, and --grep
# against "<file> <describe titles> <test title>".
ext='[^/]*\.e2e\.ts$'
perf_settings='perf\.e2e\.ts .*\(/settings/'
perf_rest='perf\.e2e\.ts (?!.*\(/settings/)'

# with_shard <n> <command...>: run <command...> with shard n's Playwright
# arguments appended.
with_shard() {
	n=$1
	shift
	case $n in
	1) "$@" "/[a-d]$ext" ;;
	2) "$@" "/(p|q|r|sc)$ext" --grep-invert "$perf_settings" ;;
	3) "$@" '/([e-o][^/]*|perf)\.e2e\.ts$' --grep-invert "$perf_rest" ;;
	4) "$@" "/(s[^c]|[t-z])$ext" ;;
	*) usage ;;
	esac
}

# list [args...]: one line per test, "<file>:<line>:<col> › <titles>".
# with_shard passes the arguments.
# shellcheck disable=SC2120
list() {
	# shellcheck disable=SC2086 # $playwright is a command and its arguments
	(cd "$root/web" && $playwright test --list "$@") | sed -n 's/^  \([^ ].*\.e2e\.ts:[0-9].*\)$/\1/p'
}

check() {
	tmp=$(mktemp -d)
	trap 'rm -rf "$tmp"' EXIT
	# shellcheck disable=SC2119 # the whole suite, no filters
	list >"$tmp/all"
	[ -s "$tmp/all" ] || {
		echo "FAIL: Playwright listed no tests" >&2
		exit 1
	}
	: >"$tmp/shards"
	n=1
	while [ "$n" -le "$total" ]; do
		with_shard "$n" list >"$tmp/$n"
		count=$(wc -l <"$tmp/$n" | tr -d ' ')
		echo "shard $n: $count tests"
		[ "$count" -gt 0 ] || {
			echo "FAIL: shard $n has no tests" >&2
			exit 1
		}
		cat "$tmp/$n" >>"$tmp/shards"
		n=$((n + 1))
	done
	status=0
	sort "$tmp/shards" | uniq -d >"$tmp/twice"
	if [ -s "$tmp/twice" ]; then
		echo "FAIL: in more than one shard:" >&2
		sed 's/^/  /' "$tmp/twice" >&2
		status=1
	fi
	sort -u "$tmp/shards" >"$tmp/ran"
	sort -u "$tmp/all" >"$tmp/want"
	comm -23 "$tmp/want" "$tmp/ran" >"$tmp/missing"
	if [ -s "$tmp/missing" ]; then
		echo "FAIL: in no shard (give the file a name scripts/ux-shard.sh covers):" >&2
		sed 's/^/  /' "$tmp/missing" >&2
		status=1
	fi
	[ "$status" -ne 0 ] || echo "ok: all $(wc -l <"$tmp/want" | tr -d ' ') tests, each in exactly one of $total shards"
	return "$status"
}

case ${1:-} in
--check)
	[ "$#" -eq 1 ] || usage
	check
	;;
--list)
	[ "$#" -eq 2 ] || usage
	with_shard "$2" list
	;;
'' | -*) usage ;;
*)
	[ "$#" -ge 2 ] || usage
	image=$1
	n=$2
	shift 2
	with_shard "$n" "$root/scripts/ux-test.sh" "$image" "$@"
	;;
esac
