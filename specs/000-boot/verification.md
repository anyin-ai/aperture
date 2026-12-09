# Verification: 000 Boot

## Verdict

**Pass.** All eight scenarios pass in CI on Linux and on a real Docker stack on Apple-silicon macOS, three times in a row with no flake. The verifier's held-out CLI boundaries and edge-port probes pass.

Last implementer commit verified: `36dfe3d4fc9c17acb97c9bb6bfff291def2240bb`

Head verified: `eccf9f2372f380cbc387e53a208d041ff5fafcaa`. It adds, after the last implementer commit, a maintainer merge of `repo-baseline` (`d7248e4`), the maintainer's `dev-setup-macos` CI job (`35b21ab`) and the test author's AC-7 step (`eccf9f2`).

Base: `main` at `2067441f151a01cef22c89fb9110aae9bf5a68a0`

This replaces the verdict on `a5470ce`, which the implementer commits `c7d9fd8` and `36dfe3d` voided.

## Scenario verdicts

Primary evidence is CI run [47260404861](https://github.com/anyin-ai/aperture/actions/runs/47260404861) on `eccf9f2`, acceptance job [144798161262](https://github.com/anyin-ai/aperture/actions/runs/47260404861/job/144798161262), Linux x86_64: 8 passed in 2.1 minutes. Second evidence is the same suite run locally by the verifier against a real Docker stack on macOS arm64, three consecutive runs: 8 passed in 1.4 minutes, 54.7 seconds and 54.3 seconds.

- **@AC-1 — pass.** The command exited with status 0 and every Aperture container reported healthy. CI 1.5 minutes; macOS 37.5 seconds from a clean checkout with no `deploy/config/.env`.
- **@AC-2 — pass.** The page showed `Aperture` and `core-api: ok`. CI 5.8 seconds; macOS 4.8 seconds.
- **@AC-3 — pass.** The edge returned HTTP 200 with `{"status":"ok"}`. CI 3.1 seconds; macOS 4.2 seconds.
- **@AC-4 — pass.** Status listed `postgres`, `traefik`, `core-api` and `web`, each healthy. CI 3.1 seconds; macOS 4.7 seconds.
- **@AC-5 — pass.** The output held core-api log lines and no web log line. CI 3.0 seconds; macOS 4.6 seconds.
- **@AC-6 — pass.** The command exited with status 0 and no Aperture container remained. CI 3.4 seconds; macOS 5.3 seconds.
- **@AC-7 — pass.** With a listener on port 8080, `aperture dev up` exited non-zero, named port 8080, and named both `--edge-port` and `APERTURE_EDGE_PORT`. The test now has one step per Then line, including the line the baseline added to the scenario. CI 617 milliseconds; macOS 658 milliseconds. Output:

  ```text
  aperture: port 8080 is already in use by another program. Free port 8080, or choose another edge port with --edge-port or APERTURE_EDGE_PORT.
  ```
- **@AC-8 — pass.** With Postgres stopped, the edge returned HTTP 503 with `{"status":"unavailable"}`. CI 16.9 seconds; macOS 19.4 seconds.

## Checks

CI run [47260404861](https://github.com/anyin-ai/aperture/actions/runs/47260404861) on `eccf9f2`, all six jobs succeeded:

| Job | Id | Result |
|---|---|---|
| build-and-test | [144798161363](https://github.com/anyin-ai/aperture/actions/runs/47260404861/job/144798161363) | success: 15 of 15 targets pass, formatting passes |
| acceptance | [144798161262](https://github.com/anyin-ai/aperture/actions/runs/47260404861/job/144798161262) | success: 8 of 8 |
| dev-setup-macos | [144798160955](https://github.com/anyin-ai/aperture/actions/runs/47260404861/job/144798160955) | success: CLI build, lint, 3 tests; `./aperture dev up` loaded `aperture/core-api:dev` and `aperture/web:dev` as `linux/arm64` and called `compose up --detach --wait` |
| compose | [144798161311](https://github.com/anyin-ai/aperture/actions/runs/47260404861/job/144798161311) | success |
| secret-scan | [144798161361](https://github.com/anyin-ai/aperture/actions/runs/47260404861/job/144798161361) | success |
| vulnerability-scan | [144798161297](https://github.com/anyin-ai/aperture/actions/runs/47260404861/job/144798161297) | success |

Local, in a fresh clone on macOS 27.2.1 arm64, Docker 29.8.2 (linux/aarch64), Bazel 9.3.3 through Bazelisk 1.27.0, Node 24.22.1:

- `bazel test --config=lint --build_tests_only=false //...`: 15 of 15 pass, including Clippy and rustfmt, the Testcontainers `//services/core-api:health_test` and `//tests/verifier/000-boot:cli_boundaries_test`. `bazel run //:format.check` passes.
- `pnpm --dir tests/acceptance exec playwright test`, three times: 24 of 24 pass, no retries (`retries: 0`, `forbidOnly: true`). This is the macOS `dev up` path that `c7d9fd8` fixed, run against a real Docker daemon, not the CI stand-in.
- Held-out edge-port probes, not committed as tests because they need Docker and a second port:

  | Probe | Expected | Observed |
  |---|---|---|
  | `aperture --edge-port 18080 dev up` | exit 0, edge on 18080 | exit 0; `GET :18080/api/v1/health` 200 |
  | Stack on 18080, another program on 8080, `aperture dev up` | non-zero, port 8080 named | exit 1, the AC-7 message (the bug `36dfe3d` fixes) |
  | Same, `APERTURE_EDGE_PORT=8080 aperture dev up` | non-zero | exit 1, same message |
  | Stack on 18080, `APERTURE_EDGE_PORT=18080 aperture dev up` | exit 0: the port is Traefik's | exit 0; `dev status` shows all four healthy |
  | `aperture dev down` | nothing left | exit 0; no Aperture container; nothing listening on 8080 or 18080 |

- Raw `curl http://localhost:8080/` returns the prerendered `core-api: <!-- -->checking`, because `apps/web/src/app/core-api-status.tsx` is a client component. `core-api: ok` appears only after the browser runs it, as AC-2 asserts through Playwright.

Anti-cheat scan of `git diff origin/main...eccf9f2` and, closely, of `a5470ce..eccf9f2`:

- No skip, focus or fixme marker; no `#[ignore]` or `@Disabled`.
- No product branch that detects a test, CI or Playwright.
- No acceptance assertion removed or weakened since `a5470ce`; the only test change adds the AC-7 step and two assertions.
- No new suppression since `a5470ce`. The two in the delivery are unchanged: the TruffleHog annotation on the JDBC template in Compose, and Next.js `ignoreBuildErrors`, which the passing `//apps/web:typecheck` covers.
- No narrative comment in the changed product code. `.github/stand-ins/docker` has no comments; its error messages are output.
- `publishes_port` has a unit test that pins both directions: a port Traefik publishes is ours, any other is not.

`aperture dev verify spec 000 --json` is not run: the spec defers `aperture dev verify`, the scorecard and mutation testing to spec 001.

## Unrequested changes

None, in the verifier's judgment.

- `c7d9fd8` (`platforms/defs.bzl`, the `image_linux` targets, the removed `--platforms` flag) makes AC-1 hold on macOS, a supported machine.
- `36dfe3d` makes AC-7 hold when an Aperture stack already runs on another port.
- `35b21ab` adds the `dev-setup-macos` CI job and `.github/stand-ins/docker`. It is grading, in a protected path, for the decision "macOS and Linux with Docker".
- `d7248e4` brings `repo-baseline` in. Its spec 000 hunk adds the AC-7 Then line and turns the open questions into decisions; its other hunks are maintainer documentation outside this spec.

## Changed expectations

- The AC-7 scenario now also requires the output to name `--edge-port` and `APERTURE_EDGE_PORT` (baseline `3ce0ccb`, merged in `d7248e4`), and its test asserts it (`eccf9f2`). The locked test file therefore changed after the earlier verdict. The spec is under the bootstrap exemption and has no `acceptance.lock`.
- CI gains a sixth required job, `dev-setup-macos`, on `macos-15`.
- No public API contract, snapshot, migration or quality threshold changed since `a5470ce`.

## Provenance observations

These are not scenario failures, but the maintainer should read them:

- The implementer commits `c7d9fd8` and `36dfe3d` and the maintainer commits `d7248e4` and `35b21ab` share one `Session` trailer, `14edf9e7-8ab8-45c0-8bb7-80911daeb7cc`. `quality/roles.yaml` rule `one-role-per-session` says no two roles in one feature share a Session. That session also wrote the CI job that grades its own macOS fix. The verifier's real-Docker macOS run is independent evidence for that fix.
- `eccf9f2` is a test-author commit on the delivery branch, in a protected path, after the implementer commits. Its author identity matches the maintainer's.

## Not verified

- Mutation score, `verification.json` and the generated scorecard: spec 000 defers them to spec 001.
- That `dev-setup-macos` fails on `b4ab125`, as `35b21ab` states, was not repeated. The real-Docker macOS run proves the fix directly.
- macOS on Intel (x86_64) and Linux arm64 were not run.
- The springdoc/PIT compatibility probe from the first verification was not repeated.
