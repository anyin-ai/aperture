# Verification: 000 Boot

## Verdict

**Pass.** All eight scenarios pass, the configuration remediation passes in Java, Rust and TypeScript, and the verifier's held-out CLI boundaries pass.

Last implementer commit verified: `a5470ce205c229a12e4302bdaa1822906ad623f9`

Base: `repo-baseline` at `41ca52a6d6bfd4bff3069abdf459d58e5b5d931b`

## Scenario verdicts

Primary evidence is CI run [46955069915](https://github.com/anyin-ai/aperture/actions/runs/46955069915), acceptance job [143726947969](https://github.com/anyin-ai/aperture/actions/runs/46955069915/job/143726947969), on the verified implementer commit and stated base. The acceptance behavior also passed on the two preceding clean CI runners before the configuration-only remediation.

- **@AC-1 — pass.** The command exited with status 0 and every reported Aperture container was healthy. Acceptance test passed in 1.9 minutes.
- **@AC-2 — pass.** The page showed `Aperture` and `core-api: ok`. Acceptance test passed in 5.5 seconds.
- **@AC-3 — pass.** The edge returned HTTP 200 with `{"status":"ok"}`. Acceptance test passed in 3.0 seconds.
- **@AC-4 — pass.** Status listed `postgres`, `traefik`, `core-api` and `web`, each healthy. Acceptance test passed in 3.1 seconds.
- **@AC-5 — pass.** Core API logs were present and web logs were absent. Acceptance test passed in 3.1 seconds.
- **@AC-6 — pass.** The command exited with status 0 and no Aperture container remained. Acceptance test passed in 3.5 seconds.
- **@AC-7 — pass.** A listener on port 8080 caused a non-zero exit and the output named port 8080. Acceptance test passed in 631 milliseconds.
- **@AC-8 — pass.** With Postgres stopped, the edge returned HTTP 503 with `{"status":"unavailable"}`. Acceptance test passed in 16.9 seconds.

## Checks

- CI: all five jobs passed: build-and-test, acceptance, compose, secret-scan and vulnerability-scan.
- CI build-and-test: all 14 tests passed, including Testcontainers health, architecture, configuration, lint and type checks.
- CI secret scan found no verified or unverified secrets; CI vulnerability scan found no issues.
- Local Bazel: all 14 non-Docker tests passed, including `//tests/verifier/000-boot:cli_boundaries_test`; formatting passed. The Docker-backed health test failed only because this environment has neither a Docker executable nor `/var/run/docker.sock`; the same test passed in current-head CI.
- Local Cargo: 32 tests passed; Clippy with warnings denied and Rust formatting passed.
- Configuration remediation: all three loader suites accept `*_FILE` only for secret keys, reject simultaneous direct and file variables, reject unreadable files, preserve inner whitespace and refuse environment-name collisions.
- Held-out test: an out-of-range edge port is rejected and named, an unknown log service is rejected and the supported `core-api` service is named, and a plain key cannot use a `*_FILE` variable.
- Anti-cheat scan: no skipped or focused tests, test-detecting product branch, weakened assertion or unexplained suppression. The TruffleHog suppression covers a password template; Next.js `ignoreBuildErrors` is backed by the passing TypeScript target; test-only branches contain tests.

`aperture dev verify spec 000 --json` exited `2` with:

```text
error: unrecognized subcommand 'verify'
```

This is not a failure for spec 000: the spec explicitly defers `aperture dev verify`, the scorecard and mutation testing to spec 001.

## Unrequested changes

None, in the verifier's judgment. Every hunk maps to the plan, a scenario, the recorded Spring Boot packaging fallback, the earlier verification, or the maintainer-approved configuration remediation.

## Changed expectations

- Commit `cb7102c` records the maintainer's decision to use one underscore for nested environment keys and updates the protected `AGENTS.md`, `specs/000-boot/plan.md` and architecture review table. The loaders and their collision checks now match that decision.
- Commit `a5470ce` adds mounted-file secret variables in all three loaders without a new dependency.
- The delivery adds an empty Flyway V1 baseline and records the Spring Boot repackaging fallback in ADR 0001.
- No public API contract, snapshot or quality threshold changed.

## Not verified

- A local clean-stack run: this verifier environment has no Docker executable or daemon. Current-head CI ran the stack and all Docker-backed checks.
- macOS behavior.
- `verification.json`, mutation score and the generated scorecard, which spec 000 defers to spec 001.
- The springdoc/PIT throwaway compatibility probe was not independently repeated.
