#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
binary="${1:-$root/bazel-bin/apps/cli/aperture}"
if [[ $binary != /* ]]; then
  binary="$PWD/$binary"
fi
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
full="$scratch/full"
author="$scratch/author"
spec=007-red
tests="tests/acceptance/$spec"
lock="specs/$spec/acceptance.lock"
export GIT_AUTHOR_NAME=Fixture GIT_AUTHOR_EMAIL=fixture@localhost
export GIT_COMMITTER_NAME=Fixture GIT_COMMITTER_EMAIL=fixture@localhost

dev() {
  "$binary" --delivery-tooling "$root" dev "$@"
}

reject() {
  local expected=$1 output
  shift
  if output="$(dev "$@" 2>&1)" || [[ "$output" != *"$expected"* ]]; then
    printf 'Expected rejection containing "%s":\n%s\n' "$expected" "$output" >&2
    exit 1
  fi
  test ! -f "$lock"
}

git init -q -b main "$full"
cd "$full"
git -C "$root" archive HEAD MODULE.bazel quality docs tests/acceptance/_harness \
  tests/acceptance/package.json tests/acceptance/playwright.config.ts | tar -xf -
cp -R "$root/tests/acceptance/001-delivery-tooling/fixtures/$spec/specs" .
git add .
git commit -qm 'test: approved fixture'
base="$(git rev-parse HEAD)"
dev spec check "$spec"
dev role start test-author "$spec" --base HEAD --product "$binary" --dir "$author"

cd "$author"
ln -s "$root/tests/acceptance/node_modules" tests/acceptance/node_modules
mkdir -p "$tests"
cat >"$tests/cli.spec.ts" <<'EOF'
import { expect, test } from "@playwright/test";
import { aperture, given, then, when } from "../_harness/index.ts";
test("@AC-1 frobnicate prints frobnicated", async () => {
  await given("a working CLI", () => expect(aperture(["dev", "--help"]).status).toBe(0));
  const result = await when("aperture dev frobnicate", () => aperture(["dev", "frobnicate"]));
  await then("the output says frobnicated", () => expect(result.stdout).toHaveLength(-1));
});
EOF
dev spec check "$spec"
reject "not an assertion" spec lock "$spec"
sed 's/toHaveLength(-1)/toBe("frobnicated")/' "$tests/cli.spec.ts" >"$scratch/test"
mv "$scratch/test" "$tests/cli.spec.ts"
metadata=.git/aperture/test-author.json
cp "$metadata" "$scratch/original"
sed "s/$base/1111111111111111111111111111111111111111/" "$scratch/original" >"$metadata"
reject "does not match" spec lock "$spec"
mv "$scratch/original" "$metadata"
dev spec lock "$spec"
grep -q "$base" "$lock"

cd "$full"
cp -R "$author/$tests" "$tests"
trailers=$'Spec: 007\nRole: test-author\nSession: fixture\nAgent: fixture\nModel: fixture'
git add "$tests"
git commit -qm 'test: add example' -m "$trailers"
reject "acceptance.lock" spec check "$spec" --only acceptance-integrity
reject "acceptance.lock" role check --base "$base"
cp "$author/$lock" "$lock"
git add "$lock"
git commit -qm 'test: include proof' -m "$trailers"
dev role check --base "$base"
dev spec check "$spec"
