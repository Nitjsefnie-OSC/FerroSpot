#!/bin/sh
# End-to-end test of image signing (decision 126) with real tools: a local
# registry, cosign, and Podman pulling under the shipped policy files
# (deploy/signing), rewritten only to name the test repository and a throwaway
# key. It shows that Podman
#   - refuses an unsigned image,
#   - accepts every digest image-sign.sh signed, by tag and by digest,
#   - refuses an image signed with another key,
# and that image-verify-signed.sh refuses to run without the policy installed.
# Keyless signing needs the workflow's identity, so only the publish job
# exercises it.
#
# Needs podman, cosign 2.x ($COSIGN), jq and network access for the registry
# image. Podman runs confined to a temporary directory: HOME (so the policy it
# reads), XDG_RUNTIME_DIR (so its own user namespace), and through
# CONTAINERS_STORAGE_CONF and CONTAINERS_CONF_OVERRIDE the graph, run and
# volume roots, with XDG_DATA_HOME and XDG_CONFIG_HOME unset. The test checks
# with `podman info` that every root is under that directory before Podman
# does anything, and only then may the cleanup run `podman system reset`, so
# your own images, containers and policy are untouched.
# Run from the repo root: scripts/test-image-signing.sh
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
registry_image=docker.io/library/registry:3@sha256:95c869e56b878d8b286aaac5ae39772c9ce0bb4fbfff740ab105ed4e3495f78e
port=${SIGN_TEST_PORT:-5568}
repo=localhost:$port/test/ferrospot
cosign=${COSIGN:-cosign}
name=ferrospot-sign-test-$$

tmp=$(mktemp -d)
confined=0
cleanup() {
	if [ "$confined" = 1 ]; then
		podman stop -t 2 "$name" > /dev/null 2>&1 || true
		# Rootless image layers belong to sub-uids, so Podman has to remove
		# them. Safe only because every root was checked to be under $tmp.
		podman system reset --force > /dev/null 2>&1 || true
	fi
	rm -rf "$tmp" 2> /dev/null || true
}
trap cleanup EXIT

unset XDG_DATA_HOME XDG_CONFIG_HOME
HOME=$tmp/home
XDG_RUNTIME_DIR=$tmp/run
CONTAINERS_STORAGE_CONF=$tmp/storage.conf
CONTAINERS_CONF_OVERRIDE=$tmp/containers.conf
export HOME XDG_RUNTIME_DIR CONTAINERS_STORAGE_CONF CONTAINERS_CONF_OVERRIDE
mkdir -m 700 "$XDG_RUNTIME_DIR"
mkdir "$HOME"
printf '[storage]\ngraphroot = "%s"\nrunroot = "%s"\n' "$tmp/storage" "$tmp/run/storage" > "$CONTAINERS_STORAGE_CONF"
printf '[engine]\ncgroup_manager = "cgroupfs"\nevents_logger = "file"\ntmp_dir = "%s"\nvolume_path = "%s"\n' \
	"$tmp/run/libpod" "$tmp/storage/volumes" > "$CONTAINERS_CONF_OVERRIDE"
roots=$(podman info --format '{{.Store.GraphRoot}} {{.Store.RunRoot}} {{.Store.VolumePath}}')
echo "podman roots: $roots"
for r in $roots; do
	case "$r" in
	"$tmp"/*) ;;
	*)
		echo "podman root $r is outside $tmp; refusing to run" >&2
		exit 1
		;;
	esac
done
confined=1

conf=$HOME/.config/containers
mkdir -p "$conf/registries.d" "$tmp/signing/registries.d" "$tmp/other" "$tmp/ctx"
failures=0

pass() { echo "ok   $1"; }
fail() {
	echo "FAIL $1" >&2
	failures=$((failures + 1))
}
# refused <name> <text> <command>...: the command must fail and say <text>.
refused() {
	rname=$1
	text=$2
	shift 2
	if "$@" > "$tmp/out" 2>&1; then
		fail "$rname (succeeded)"
	elif grep -q "$text" "$tmp/out"; then
		pass "$rname"
	else
		fail "$rname (failed for another reason: $(tail -n 1 "$tmp/out"))"
	fi
}
accepted() {
	aname=$1
	shift
	if "$@" > "$tmp/out" 2>&1; then
		pass "$aname"
	else
		fail "$aname: $(tail -n 3 "$tmp/out")"
	fi
}

# The registry speaks plain HTTP on loopback.
printf '[[registry]]\nlocation = "localhost:%s"\ninsecure = true\n' "$port" > "$conf/registries.conf"
export COSIGN_SIGN_FLAGS="--tlog-upload=false --allow-http-registry"
export COSIGN_VERIFY_FLAGS="--insecure-ignore-tlog=true --allow-http-registry"

podman run -d --rm --name "$name" --network host \
	-e "REGISTRY_HTTP_ADDR=127.0.0.1:$port" "$registry_image" > /dev/null
i=0
until curl -fsS "http://localhost:$port/v2/" > /dev/null 2>&1; do
	i=$((i + 1))
	if [ "$i" -gt 30 ]; then
		echo "the registry did not start" >&2
		exit 1
	fi
	sleep 1
done

# push_image <tag>: a two-platform image from scratch (no emulation needed);
# writes its index digest to $tmp/<tag>.digest and platforms to $tmp/<tag>.tsv.
push_image() {
	echo "$1" > "$tmp/ctx/content"
	printf 'FROM scratch\nCOPY content /content\n' > "$tmp/ctx/Containerfile"
	podman build -q --platform linux/amd64,linux/arm64 --manifest "local-$1" "$tmp/ctx" > /dev/null
	podman manifest push -q --all --digestfile "$tmp/$1.digest" "local-$1" "docker://$repo:$1"
	curl -fsS -H 'Accept: application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json' \
		"http://localhost:$port/v2/test/ferrospot/manifests/$1" > "$tmp/$1.json"
	"$here/image-platforms.sh" "$tmp/$1.json" 2 > "$tmp/$1.tsv"
}

# Two throwaway keys: "project" stands in for the real one, "other" is not in
# the policy.
(cd "$tmp/signing" && COSIGN_PASSWORD=throwaway "$cosign" generate-key-pair > /dev/null 2>&1)
(cd "$tmp/other" && COSIGN_PASSWORD=throwaway "$cosign" generate-key-pair > /dev/null 2>&1)

# The shipped policy, with only the repository and the key replaced.
jq --arg repo "$repo" --arg key "$(base64 -w0 "$tmp/signing/cosign.pub")" '
	.transports.docker = {($repo): .transports.docker["ghcr.io/gx1400/ferrospot"]}
	| .transports.docker[$repo][0].keyData = $key' \
	"$root/deploy/signing/policy.json" > "$tmp/signing/policy.json"
sed "s|ghcr.io/gx1400/ferrospot|$repo|" "$root/deploy/signing/registries.d/ferrospot.yaml" \
	> "$tmp/signing/registries.d/ferrospot.yaml"

sign() { # <key dir> <tag>
	COSIGN_PASSWORD=throwaway COSIGN_PRIVATE_KEY=$(cat "$1/cosign.key") \
		"$here/image-sign.sh" "$repo" "$(cat "$tmp/$2.digest")" < "$tmp/$2.tsv"
}
verify() { # <tag>
	"$here/image-verify-signed.sh" "$tmp/signing" "$repo" "$(cat "$tmp/$1.digest")" < "$tmp/$1.tsv"
}

push_image good
push_image bad
accepted "sign: every digest of an image" sign "$tmp/signing" good
accepted "sign: another image with a key the policy doesn't name" sign "$tmp/other" bad
refused "verify: refuses to run before the policy is installed" "install the documented policy" verify good

cp "$tmp/signing/policy.json" "$conf/policy.json"
cp "$tmp/signing/registries.d/ferrospot.yaml" "$conf/registries.d/ferrospot.yaml"

push_image unsigned
refused "policy: an unsigned image is refused" "A signature was required" podman pull -q "$repo:unsigned"
accepted "policy: the signed image pulls by tag" podman pull -q "$repo:good"
accepted "verify: every signed digest pulls and verifies" verify good
refused "policy: an image signed with another key is refused" "signature verification failed" podman pull -q "$repo:bad"
refused "verify: an image signed with another key fails" "signature verification failed" verify bad
refused "sign: no key, nothing signed" "COSIGN_PRIVATE_KEY is empty" \
	"$here/image-sign.sh" "$repo" "$(cat "$tmp/unsigned.digest")" < "$tmp/unsigned.tsv"

if [ "$failures" -ne 0 ]; then
	echo "$failures test(s) failed" >&2
	exit 1
fi
echo "all image signing tests passed"
