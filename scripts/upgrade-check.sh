#!/bin/sh
# Upgrade check (NFR-12, #147): moving from one image to the next keeps
# /config and /data, with no manual step in between.
#
# It runs the old image the way the quadlet does (deploy/ferrospot.container:
# read-only root, no capabilities, host network, bind-mounted /config, /data
# and /backup), creates the admin with the setup code, applies a config and
# leaves a file of its own in /data. Then it stops the container and starts
# the new image on the same folders with the same options, and changes
# nothing else. It checks that:
#   - the new image comes up healthy (`ferrospot --health-check`);
#   - the config file is byte for byte the same, and the API still serves it;
#   - every file in /config and /data is still there, and the admin account,
#     the broker passwords, the radio id and the file of our own are
#     unchanged;
#   - the admin signs in with the old password, and no setup code appears;
#   - the radio programs run (mosquitto, mmdvm-host, the gateways).
#
# Usage: scripts/upgrade-check.sh <old image> <new image> [port]
#   e.g. scripts/upgrade-check.sh ghcr.io/gx1400/ferrospot:sha-ad4c099 \
#          ghcr.io/gx1400/ferrospot:0.1.0-rc.1
# Env: ENGINE=docker|podman (default: docker if present, else podman)
#      MQTT_PORT (default 18831): the embedded broker's port, off the default
#      FSP_RUN_OPTS: extra `run` options for both containers
#      KEEP=1: keep the folders and print where they are (they belong to the
#      container's uid; remove them with the engine, see cleanup below)
# Both images must be pulled or loaded already; nothing is pulled here.
set -eu

usage() {
	echo "Usage: $0 <old image> <new image> [port]" >&2
	exit 2
}
[ $# -ge 2 ] && [ $# -le 3 ] || usage
old=$1
new=$2
[ -n "$old" ] && [ -n "$new" ] || usage
port=${3:-18090}
case $port in
'' | *[!0-9]*) usage ;;
esac
mqtt_port=${MQTT_PORT:-18831}
engine=${ENGINE:-$(command -v docker >/dev/null 2>&1 && echo docker || echo podman)}
name="fsp-upgrade-$$"
api="http://127.0.0.1:${port}"

for img in "$old" "$new"; do
	"$engine" image inspect "$img" >/dev/null 2>&1 || {
		echo "upgrade-check: image $img is not here; pull or load it first" >&2
		exit 2
	}
done

# shellcheck source=/dev/null # lib/fsp-auth.sh, checked on its own
. "$(dirname "$0")/lib/fsp-auth.sh"
dir=$(mktemp -d)
jar="$dir/jar"
mkdir "$dir/config" "$dir/data" "$dir/backup"

case $engine in
*podman*) run_owner=U ;;
*) run_owner=uid=1000,gid=1000 ;;
esac

# as_root <args>: a throwaway container of the new image, as root, with the
# test folder at /x. The folders must belong to the container user (the
# quick start's `podman unshare chown`), and only the engine can give them
# back for removal.
as_root() {
	_cmd=$1
	shift
	"$engine" run --rm --user 0 --network none --entrypoint "$_cmd" -v "$dir:/x" "$new" "$@" >/dev/null 2>&1
}

cleanup() {
	"$engine" rm -f "$name" >/dev/null 2>&1 || true
	if [ "${KEEP:-0}" = 1 ]; then
		echo "upgrade-check: kept $dir" >&2
	else
		# Rootless podman maps the container's root to us; Docker's is root.
		case $engine in
		*podman*) as_root chown -R 0:0 /x || true ;;
		*) as_root chown -R "$(id -u):$(id -g)" /x || true ;;
		esac
		rm -rf "$dir"
	fi
}
trap cleanup EXIT

fail() {
	echo "FAIL: $*" >&2
	"$engine" logs "$name" 2>&1 | tail -40 >&2 || true
	exit 1
}

as_root chown -R 1000:1000 /x/config /x/data /x/backup || fail "could not hand the folders to uid 1000"

# start <image>: the quadlet's options, the same for both images.
start() {
	# shellcheck disable=SC2086 # FSP_RUN_OPTS holds several options
	"$engine" run ${FSP_RUN_OPTS:-} -d --name "$name" --network host \
		--cap-drop=ALL --security-opt=no-new-privileges:true --pids-limit 256 \
		--read-only -e S6_READ_ONLY_ROOT=1 \
		--tmpfs "/run:rw,exec,nosuid,nodev,size=64m,${run_owner}" \
		--tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m,mode=1777 \
		-v "$dir/config:/config" -v "$dir/data:/data" -v "$dir/backup:/backup" \
		-e FSP_LISTEN="127.0.0.1:${port}" -e FSP_MQTT_PORT="$mqtt_port" \
		"$1" >/dev/null || fail "$1 did not start"
	i=0
	until curl -fsS "$api/api/v1/health" >/dev/null 2>&1; do
		i=$((i + 1))
		[ "$i" -lt 60 ] || fail "$1: API did not answer on port ${port}"
		sleep 1
	done
}

# healthy: the quadlet's health check passes (Notify=healthy waits on it).
healthy() {
	i=0
	until "$engine" exec "$name" ferrospot --health-check >/dev/null 2>&1; do
		i=$((i + 1))
		[ "$i" -lt 90 ] || fail "$1: ferrospot --health-check never passed"
		sleep 1
	done
}

# inventory <file>: sha256 and path of every file under /config and /data.
inventory() {
	"$engine" exec "$name" sh -c 'find /config /data -type f -exec sha256sum {} + | sort -k2' >"$1" ||
		fail "could not list /config and /data"
}

# stable <image>: the programs a configured hotspot runs are up for 2 s.
stable() {
	sleep 3
	for svc in mosquitto ferrospot mmdvm-host dmrgateway ysfgateway; do
		st=$("$engine" exec "$name" /command/s6-svstat -o up,updownfor "/run/service/${svc}") ||
			fail "$1: no status for ${svc}"
		# shellcheck disable=SC2086 # split "up updownfor" into $1 $2
		set -- "$1" $st
		[ "$2" = true ] && [ "$3" -ge 2 ] || fail "$1: service ${svc} not stable (up=$2, ${3}s)"
	done
}

echo "upgrade-check: $old -> $new ($engine)"

# --- the old image: first run, as a new user would -----------------------------
start "$old"
csrf=$(fsp_sign_in "$engine" "$name" "$api" "$jar") || fail "$old: first-run admin setup"
[ -n "$csrf" ] || fail "$old: no CSRF token after setup"
# The simulator example: a null modem, so the health check passes without a
# radio, and no downloads (CI and the toolbox ask no real server).
"$engine" exec "$name" cat /usr/share/ferrospot/examples/simulator.toml |
	curl -fsS -b "$jar" -H "X-CSRF-Token: ${csrf}" -X PUT -H 'Content-Type: application/toml' \
		--data-binary @- "$api/api/v1/config" >/dev/null || fail "$old: config not applied"
"$engine" exec "$name" sh -c 'echo "kept by the upgrade check" >/data/notes.txt'
healthy "$old"
stable "$old"
config_before=$(curl -fsS -b "$jar" "$api/api/v1/config") || fail "$old: GET /api/v1/config"
inventory "$dir/before"
echo "ok: $old set up: admin, config, $(wc -l <"$dir/before") files in /config and /data"
"$engine" stop -t 20 "$name" >/dev/null || fail "$old did not stop cleanly"
"$engine" rm "$name" >/dev/null || fail "could not remove the old container"

# --- the new image on the same folders: nothing changed in between ---------
start "$new"
healthy "$new"
echo "ok: $new healthy on the old folders"
setup_codes=$("$engine" logs "$name" 2>&1 | grep -c 'Setup code:' || true)
[ "$setup_codes" = 0 ] || fail "$new printed a setup code although the admin exists"
csrf=$(fsp_sign_in "$engine" "$name" "$api" "$jar") || fail "$new: the old admin password no longer signs in"
echo "ok: the admin signs in with the old password; no setup code"
stable "$new"
echo "ok: the radio programs run"
inventory "$dir/after"

# Every file is still there.
missing=$(awk '{ print $2 }' "$dir/before" | while read -r f; do
	grep -q " ${f}\$" "$dir/after" || echo "$f"
done)
[ -z "$missing" ] || fail "files gone after the upgrade: $missing"
# These are the user's: the new image must not change them. Everything else
# (downloads, caches) may be refreshed. The config is compared byte for byte
# because no image migrates it yet; once one does (NFR-12 allows automatic
# changes on start), compare the API's view of it for that pair instead.
for f in /config/ferrospot.toml /data/secrets/accounts.json /data/radio-id /data/notes.txt; do
	b=$(grep " ${f}\$" "$dir/before" | cut -d' ' -f1)
	a=$(grep " ${f}\$" "$dir/after" | cut -d' ' -f1)
	[ -n "$b" ] || fail "$old did not write $f"
	[ "$a" = "$b" ] || fail "$f changed in the upgrade"
done
grep ' /data/secrets/' "$dir/before" | while read -r b f; do
	grep -qx "$b  $f" "$dir/after" || {
		echo "FAIL: secret $f changed in the upgrade" >&2
		exit 1
	}
done || fail "a secret changed"
echo "ok: all $(wc -l <"$dir/before") files kept; config, accounts, secrets, radio id and our file unchanged"
changed=$(diff "$dir/before" "$dir/after" | sed -n 's/^> [0-9a-f]*  //p' | tr '\n' ' ')
[ -z "$changed" ] || echo "note: refreshed or new files (allowed): $changed"

config_after=$(curl -fsS -b "$jar" "$api/api/v1/config") || fail "$new: GET /api/v1/config"
printf '%s' "$config_after" | grep -Eq 'callsign"? *[:=] *"N0CALL"' ||
	fail "$new does not serve the kept config: $(printf '%s' "$config_after" | head -c 300)"
if [ "$config_after" = "$config_before" ]; then
	echo "ok: the API serves the same config"
else
	echo "note: the API's view of the config differs (new optional settings with their defaults are allowed)"
fi

"$engine" stop -t 20 "$name" >/dev/null || fail "$new did not stop cleanly"
echo "upgrade-check: passed"
