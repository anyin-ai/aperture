#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
binary="${1:-$root/bazel-bin/apps/cli/aperture}"
if [[ $binary != /* ]]; then
  binary="$PWD/$binary"
fi
fixture="$(mktemp -d)"
trap 'rm -rf "$fixture"' EXIT

cp -R "$root/tests/acceptance/001-delivery-tooling/fixtures/005-untested/." "$fixture/"
cp -R "$root/quality" "$fixture/quality"
cp "$root/MODULE.bazel" "$fixture/MODULE.bazel"
mkdir -p "$fixture/docs"
cp "$root/docs/glossary.md" "$fixture/docs/glossary.md"
test_file="$fixture/tests/acceptance/005-untested/ac-1-greeting-prints-hello.spec.ts"
cat >>"$test_file" <<'EOF'

/*
test("@AC-2 block commented", async () => {});
*/
// test("@AC-2 line commented", async () => {});
const embedded = `
test("@AC-2 template literal", async () => {});
`;
EOF

set +e
output="$(
  cd "$fixture"
  "$binary" --delivery-tooling "$root" dev spec check 005-untested --only scenario-trace 2>&1
)"
status=$?
set -e

if [[ $status -eq 0 || $output != *"@AC-2"* || $output != *"has no acceptance test"* ]]; then
  printf 'non-executable test calls satisfied scenario-trace:\n%s\n' "$output" >&2
  exit 1
fi

cat >>"$test_file" <<'EOF'

test("@AC-2 executable", async () => {});
EOF

(
  cd "$fixture"
  "$binary" --delivery-tooling "$root" dev spec check 005-untested --only scenario-trace
)
