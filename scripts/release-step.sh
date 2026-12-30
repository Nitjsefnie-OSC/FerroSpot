#!/bin/sh
# The image workflow's release steps (#420, decision 143); tested in
# scripts/shell-tests.sh.
#
# usage: release-step.sh prepare
#   The prepare job's step. On a tag (GITHUB_REF_TYPE=tag) it prints the
#   image tags `scripts/release.mjs tags` gives GITHUB_REF_NAME, one per line,
#   and writes them space-separated as `tags=` to GITHUB_OUTPUT; any failure
#   fails the step, so a bad tag publishes nothing. On any other run it
#   appends `release.mjs dry-run` (what a candidate tagged on this commit
#   would publish) to GITHUB_STEP_SUMMARY. The dry run is information only:
#   if it fails, the step warns and still succeeds, so a broken dry run
#   never stops `main` from publishing `:main`.
#   Reads IMAGE, GITHUB_REF_TYPE, GITHUB_REF_NAME, GITHUB_REPOSITORY,
#   GITHUB_OUTPUT and GITHUB_STEP_SUMMARY.
#
# usage: release-step.sh latest-flag "<release tags>"
#   Prints the `gh release create` flag for GitHub's "latest release":
#   --latest=true when the image tags include `:latest`, else --latest=false,
#   so a fix on an older line never becomes the latest release.
set -euf

root=$(cd "$(dirname "$0")/.." && pwd)

prepare() {
	if [ "$GITHUB_REF_TYPE" = tag ]; then
		tags=$(node "$root/scripts/release.mjs" tags "$GITHUB_REF_NAME" --image "$IMAGE")
		printf '%s\n' "$tags"
		echo "tags=$(printf '%s\n' "$tags" | tr '\n' ' ')" >>"$GITHUB_OUTPUT"
		return 0
	fi
	notes=$(mktemp)
	rc=0
	node "$root/scripts/release.mjs" dry-run --image "$IMAGE" --repo "$GITHUB_REPOSITORY" >"$notes" || rc=$?
	cat "$notes" >>"$GITHUB_STEP_SUMMARY"
	rm -f "$notes"
	if [ "$rc" -ne 0 ]; then
		echo "::warning::The release dry run failed (exit $rc); it is information only, so the build goes on. Fix it before tagging: node scripts/release.mjs dry-run"
		printf '\n**Release dry run failed** (exit %s): fix it before tagging. The build goes on.\n' "$rc" >>"$GITHUB_STEP_SUMMARY"
	fi
}

latest_flag() {
	for tag in $1; do
		case $tag in
		*:latest)
			echo --latest=true
			return 0
			;;
		esac
	done
	echo --latest=false
}

case ${1-} in
prepare)
	[ $# -eq 1 ] || {
		echo "usage: release-step.sh prepare | latest-flag <tags>" >&2
		exit 2
	}
	prepare
	;;
latest-flag)
	[ $# -eq 2 ] || {
		echo "usage: release-step.sh prepare | latest-flag <tags>" >&2
		exit 2
	}
	latest_flag "$2"
	;;
*)
	echo "usage: release-step.sh prepare | latest-flag <tags>" >&2
	exit 2
	;;
esac
