# Verification: 000 Boot

## Verdict

**Fail.** All eight acceptance scenarios pass, but the delivery violates the configuration contract required by `AGENTS.md` and the plan.

Last implementer commit verified: `7a7ac627a68660547d3a9aa611d48a978e1fea46`

Base: `repo-baseline` at `41ca52a6d6bfd4bff3069abdf459d58e5b5d931b`

## IMPL-routed failure

The plan requires each language's configuration loader to follow the configuration rules in `AGENTS.md`. That contract maps `database.url` to `APERTURE_DATABASE__URL`, using two underscores for nesting, and permits a secret through a mounted file named by a `*_FILE` variable.

The Java, Rust and TypeScript loaders instead map dots to one underscore, explicitly reject the double-underscore spelling, and implement no `*_FILE` source. A held-out CLI probe produced:

```text
$ APERTURE_EDGE__PORT=9090 target/debug/aperture dev status
aperture: unknown configuration variable APERTURE_EDGE__PORT
```

Exit status: `2`

Route: **IMPL**. The failure is in product configuration code and its unit tests, not in a scenario or acceptance test.

## Scenario verdicts

Evidence is CI run [46841476571](https://github.com/anyin-ai/aperture/actions/runs/46841476571), acceptance job [143323754972](https://github.com/anyin-ai/aperture/actions/runs/46841476571/job/143323754972), on the verified implementer commit merged with the stated base. The flake repeat in CI run [46843827815](https://github.com/anyin-ai/aperture/actions/runs/46843827815), acceptance job [143330931431](https://github.com/anyin-ai/aperture/actions/runs/46843827815/job/143330931431), passed all eight scenarios again after the verifier report was added.

- **@AC-1 — pass.** The command exited with status 0 and every reported Aperture container was healthy. Acceptance test passed in 3.5 minutes.
- **@AC-2 — pass.** The page showed `Aperture` and `core-api: ok`. Acceptance test passed in 5.7 seconds.
- **@AC-3 — pass.** The edge returned HTTP 200 with `{"status":"ok"}`. Acceptance test passed in 3.4 seconds.
- **@AC-4 — pass.** Status listed `postgres`, `traefik`, `core-api` and `web`, each healthy. Acceptance test passed in 3.7 seconds.
- **@AC-5 — pass.** Core API logs were present and web logs were absent. Acceptance test passed in 3.6 seconds.
- **@AC-6 — pass.** The command exited with status 0 and no Aperture container remained. Acceptance test passed in 4.1 seconds.
- **@AC-7 — pass.** A listener on port 8080 caused a non-zero exit and the output named port 8080. Acceptance test passed in 799 milliseconds.
- **@AC-8 — pass.** With Postgres stopped, the edge returned HTTP 503 with `{"status":"unavailable"}`. Acceptance test passed in 17.8 seconds.

## Checks

- CI: all five jobs passed: build-and-test, acceptance, compose, secret-scan and vulnerability-scan.
- Acceptance flake repeat: 8 of 8 scenarios passed again on a fresh CI runner.
- CI build-and-test: 14 of 14 tests passed, including Testcontainers health, architecture, lint and type checks.
- CI secret scan: 0 verified and 0 unverified secrets in 822,729 bytes.
- CI vulnerability scan: no issues found.
- Local non-Docker Bazel checks: 13 of 13 passed; formatting passed.
- Local Cargo checks: 25 of 25 tests passed.
- Anti-cheat scan: no skipped or focused tests and no test-detecting product branch. The one TruffleHog suppression describes a password template. Next.js `ignoreBuildErrors` is backed by the separately passing TypeScript target. ArchUnit's empty-domain allowance still checks any domain classes that exist.
- No held-out test was committed because the delivery verdict is failing.

`aperture dev verify spec 000 --json` exited `2` with:

```text
error: unrecognized subcommand 'verify'
```

This is not routed to IMPL: the spec explicitly makes `aperture dev verify`, the scorecard and mutation testing non-goals until spec 001.

## Unrequested changes

None, in the verifier's judgment. The changed hunks map to the plan's toolchains, configuration loaders, deployables, Compose stack, edge, CLI, CI, acceptance tests, or the Spring Boot packaging fallback recorded in ADR 0001.

## Not verified

- A local clean-stack run and local Docker-based held-out probes: this verifier environment has no Docker executable or daemon.
- macOS behavior.
- `verification.json`, mutation score and the generated scorecard, which start with spec 001.
