#!/usr/bin/env bash
set -euo pipefail

binary="$1"

expect_failure() {
  local output status
  set +e
  output="$("${@:2}" 2>&1)"
  status=$?
  set -e
  if [[ $status -eq 0 ]]; then
    printf '%s unexpectedly succeeded\n' "$1" >&2
    exit 1
  fi
  printf '%s' "$output"
}

output="$(expect_failure edge-port "$binary" --edge-port 65536 dev status)"
[[ $output == *"65536"* ]] || {
  printf 'out-of-range port was not named: %s\n' "$output" >&2
  exit 1
}

output="$(expect_failure service "$binary" dev logs redis)"
[[ $output == *"redis"* && $output == *"core-api"* ]] || {
  printf 'unknown service did not name the request and supported service: %s\n' "$output" >&2
  exit 1
}

output="$(
  expect_failure plain-file-env env APERTURE_EDGE_PORT_FILE=/not-used "$binary" dev status
)"
[[ $output == *"unknown configuration variable APERTURE_EDGE_PORT_FILE"* ]] || {
  printf 'plain key accepted a secret-file variable: %s\n' "$output" >&2
  exit 1
}
