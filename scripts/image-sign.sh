#!/bin/sh
# usage: image-sign.sh <image> <index digest> < platforms.tsv
# Signs <image>@<digest> with cosign for every "<digest><TAB><platform>" line
# (the output of image-platforms.sh) and then for the index (decision 126).
# Podman checks the signature of the platform image it pulls, so an index
# signature alone would leave every hotspot refusing the image.
#
# Each digest is signed with the project key ($COSIGN_PRIVATE_KEY and
# $COSIGN_PASSWORD), which is what a hotspot's policy.json checks. With
# IMAGE_SIGN_KEYLESS=1 it is also signed keyless, with the workflow's identity:
# a public record that image-verify-signed.sh checks in CI. Podman can't match
# that identity (it is a URI, and policy.json takes an email only), which is
# why there are two signatures.
#
# Needs cosign 2.x: Podman can't read the bundle format cosign 3 writes.
# $COSIGN names the binary; $COSIGN_SIGN_FLAGS adds flags (tests only: a local
# registry over HTTP, no transparency log).
set -euf

if [ $# -ne 2 ]; then
	echo "usage: image-sign.sh <image> <index digest> < platforms.tsv" >&2
	exit 2
fi
image=$1
index=$2
cosign=${COSIGN:-cosign}
tab=$(printf '\t')

if [ -z "${COSIGN_PRIVATE_KEY:-}" ]; then
	echo "image-sign.sh: COSIGN_PRIVATE_KEY is empty; nothing is published unsigned" >&2
	exit 1
fi

check_digest() {
	case "$1" in
	sha256:*[!0-9a-f]* | sha256:) return 1 ;;
	sha256:*) [ "${#1}" -eq 71 ] ;;
	*) return 1 ;;
	esac
}

digests=
while IFS="$tab" read -r digest platform; do
	if [ -z "$platform" ] || ! check_digest "$digest"; then
		echo "image-sign.sh: malformed line: ${digest}${tab}${platform}" >&2
		exit 1
	fi
	digests="$digests $digest"
done
if [ -z "$digests" ]; then
	echo "image-sign.sh: no platform images to sign" >&2
	exit 1
fi
if ! check_digest "$index"; then
	echo "image-sign.sh: malformed index digest: $index" >&2
	exit 1
fi

set +f
for digest in $digests "$index"; do
	echo "::group::sign ${digest}"
	# shellcheck disable=SC2086 # flags are separate words on purpose
	"$cosign" sign --yes --key env://COSIGN_PRIVATE_KEY ${COSIGN_SIGN_FLAGS:-} "${image}@${digest}"
	if [ "${IMAGE_SIGN_KEYLESS:-0}" = 1 ]; then
		# shellcheck disable=SC2086
		"$cosign" sign --yes ${COSIGN_SIGN_FLAGS:-} "${image}@${digest}"
	fi
	echo "::endgroup::"
done
