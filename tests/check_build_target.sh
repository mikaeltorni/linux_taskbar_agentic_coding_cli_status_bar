#!/usr/bin/env bash
# Verify that the public release builder publishes both binaries from Cargo's target directory.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT
mkdir -p "$fixture/home" "$fixture/bin" "$fixture/caller"
cat > "$fixture/bin/cargo" <<'CARGO'
#!/usr/bin/env bash
set -euo pipefail
test "$#" = 5
test "$1 $2 $3 $4" = 'build --release --locked --bin'
target="${CARGO_TARGET_DIR:-target}/release"
mkdir -p "$target"
printf '%s\n' "$5" > "$target/$5"
chmod +x "$target/$5"
CARGO
chmod +x "$fixture/bin/cargo"

cd "$fixture/caller"
case_number=0
for target in '' "$fixture/build output" 'relative output'; do
  case_number=$((case_number + 1))
  checkout="$fixture/repo-$case_number"
  mkdir -p "$checkout/scripts"
  cp "$root/scripts/build_agentic_cli_status.sh" "$checkout/scripts/"
  for binary in agentic-cli-status harbor-taskbar; do
    if ! result=$(env -u SUDO_USER PATH="$fixture/bin:/usr/bin:/bin" HOME="$fixture/home" \
      CARGO_TARGET_DIR="$target" bash "$checkout/scripts/build_agentic_cli_status.sh" --bin "$binary" --print); then
      printf 'Build failed for %s with CARGO_TARGET_DIR=%q\n' "$binary" "$target" >&2
      exit 1
    fi
    test "$result" = "$checkout/dist/$binary"
    test -x "$result"
    test "$(cat "$result")" = "$binary"
  done
done
test ! -d "$fixture/caller/relative output"
printf 'PASS: both release binaries publish from default, absolute and relative Cargo targets\n'
