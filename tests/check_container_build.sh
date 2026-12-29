#!/usr/bin/env bash
# Exercise the release builder without exposing host toolchains or engines.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT
mkdir -p "$fixture"/{bin,home,scripts,src,dist,target/release}
cp "$root/scripts/build_agentic_cli_status.sh" "$fixture/scripts/"
for tool in bash dirname find head grep id mkdir mktemp mv rm; do
  ln -s "$(command -v "$tool")" "$fixture/bin/$tool"
done
cat >"$fixture/bin/docker" <<'ENGINE'
#!/bin/bash
set -eu
touch_marker="$HOME/ran"
echo ran >"$touch_marker"
[[ " $* " == *" cargo build --release --locked --bin agentic-cli-status " ]] || exit 25
[[ $CASE != failed-* ]] || exit 23
echo rebuilt >"$TARGET"
ENGINE
cat >"$fixture/bin/install" <<'INSTALL'
#!/bin/bash
if [[ $CASE == copy-error ]]; then
  echo partial >"${!#}"
  exit 24
fi
exec /usr/bin/install "$@"
INSTALL
chmod +x "$fixture/bin/"{docker,install}
dist="$fixture/dist/agentic-cli-status"
target="$fixture/target/release/agentic-cli-status"
touch "$fixture"/Cargo.{lock,toml} "$fixture/src/main.rs"
for scenario in failed-stale failed-fresh copy-error success offline-stale offline-fresh; do
  echo "Testing $scenario"
  echo previous >"$dist"
  echo cached >"$target"
  chmod +x "$dist" "$target"
  touch -d '2 hours ago' "$dist"
  [[ $scenario != *-stale ]] || touch -d '1 hour ago' "$target"
  rm -f "$fixture/home/ran"
  [[ $scenario != offline-* ]] || rm -f "$fixture/bin/docker"
  status=0
  result=$(env -i HOME="$fixture/home" PATH="$fixture/bin" TARGET="$target" CASE="$scenario" \
    bash "$fixture/scripts/build_agentic_cli_status.sh" --print) || status=$?
  [[ $scenario == offline-* || -f "$fixture/home/ran" ]]
  case "$scenario" in
    success|offline-fresh)
      expected=rebuilt
      [[ $scenario != offline-fresh ]] || expected=cached
      [[ $status == 0 && $result == "$dist" && $(<"$dist") == "$expected" ]] ;;
    *) [[ $status != 0 && -z $result && $(<"$dist") == previous ]] ;;
  esac
  [[ -x $dist && $(find "$fixture/dist" -type f | wc -l) == 1 ]]
done
