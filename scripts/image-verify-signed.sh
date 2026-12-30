#!/bin/sh
# usage: image-verify-signed.sh <signing dir> <image> <index digest> < platforms.tsv
# Checks the signatures image-sign.sh made, the way a hotspot does (decision
# 126): pulls <image>@<digest> with Podman for every "<digest><TAB><platform>"
# line and for the index, under the policy files in <signing dir>
# (deploy/signing: policy.json and registries.d/). They must already be
# installed for this user exactly as the quick start says, in
# ~/.config/containers/; the script refuses to run otherwise, so a pull can't
# pass because no policy applied.
#
# Then cosign checks the same digests against <signing dir>/cosign.pub, and
# with IMAGE_SIGN_KEYLESS=1 against the workflow identity in
# $IMAGE_SIGN_IDENTITY (issuer: GitHub Actions). It fails on a digest that
# carries a sigstore bundle (such as a provenance attestation pushed to the
# registry): cosign 2.6 then checks only bundles and no longer sees these
# signatures, which is why image.yml keeps the attestation out of the
# registry (decision 141).
# $COSIGN names the binary; $COSIGN_VERIFY_FLAGS adds flags (tests only).
set -euf

if [ $# -ne 3 ]; then
	echo "usage: image-verify-signed.sh <signing dir> <image> <index digest> < platforms.tsv" >&2
	exit 2
fi
dir=$1
image=$2
index=$3
cosign=${COSIGN:-cosign}
conf="$HOME/.config/containers"
tab=$(printf '\t')

for f in policy.json registries.d/ferrospot.yaml; do
	if ! cmp -s "$dir/$f" "$conf/$f"; then
		echo "image-verify-signed.sh: $conf/$f is not $dir/$f; install the documented policy first" >&2
		exit 1
	fi
done

# Same check as image-sign.sh, so the two scripts refuse the same input.
check_digest() {
	case "$1" in
	sha256:*[!0-9a-f]* | sha256:) return 1 ;;
	sha256:*) [ "${#1}" -eq 71 ] ;;
	*) return 1 ;;
	esac
}
if ! check_digest "$index"; then
	echo "image-verify-signed.sh: malformed index digest: $index" >&2
	exit 1
fi

digests=
while IFS="$tab" read -r digest platform; do
	if [ -z "$platform" ] || ! check_digest "$digest"; then
		echo "image-verify-signed.sh: malformed line: ${digest}${tab}${platform}" >&2
		exit 1
	fi
	digests="$digests $digest"
done
if [ -z "$digests" ]; then
	echo "image-verify-signed.sh: no platform images to verify" >&2
	exit 1
fi
if [ "${IMAGE_SIGN_KEYLESS:-0}" = 1 ] && [ -z "${IMAGE_SIGN_IDENTITY:-}" ]; then
	echo "image-verify-signed.sh: IMAGE_SIGN_KEYLESS=1 needs IMAGE_SIGN_IDENTITY" >&2
	exit 1
fi

set +f
for digest in $digests "$index"; do
	echo "::group::verify ${digest}"
	podman pull -q "${image}@${digest}"
	# shellcheck disable=SC2086 # flags are separate words on purpose
	"$cosign" verify --key "$dir/cosign.pub" ${COSIGN_VERIFY_FLAGS:-} "${image}@${digest}" > /dev/null
	if [ "${IMAGE_SIGN_KEYLESS:-0}" = 1 ]; then
		# shellcheck disable=SC2086
		"$cosign" verify --certificate-identity "$IMAGE_SIGN_IDENTITY" \
			--certificate-oidc-issuer https://token.actions.githubusercontent.com \
			${COSIGN_VERIFY_FLAGS:-} "${image}@${digest}" > /dev/null
	fi
	echo "::endgroup::"
done
echo "image-verify-signed.sh: every digest pulls under the documented policy"
