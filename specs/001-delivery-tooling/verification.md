# Verification: spec 001 delivery tooling

Verdict: **FAIL. `@AC-6` fails a held-out executable-test check.**

Last implementer commit: `89446e54379e325a789a5584f57ee95b19afe623` (verified).

## Outcome

The branch implements the 33 requested CLI examples, and all 33 locked acceptance tests pass. A clean stack started from nothing also becomes healthy and passes `aperture dev doctor`.

The delivery is not ready to merge because `scenario-trace` treats a Playwright `test(...)` call inside a block comment as an executable acceptance test. A spec can therefore be reported as tested when no test runs. This is an implementation failure for `@AC-6`.

The automated role-separation gate also remains unable to place the implementer and verifier models because `quality/roles.yaml` has an empty `model_families` mapping. Branch protection is unset. The interpretation of accepted disputes in `@AC-28` relative to ADR 0009 remains with the maintainer. These three items are reported and were not changed.

## Evidence per scenario

`reports/acceptance/001-delivery-tooling.xml` records 33 of 33 locked scenarios passing. Repeating every scenario five times produced 165 of 165 passes with no flakes.

| Scenario | Verdict | Observable evidence |
| --- | --- | --- |
| `@AC-1` | pass | `spec new` created the requested spec and plan files with their required headings. |
| `@AC-2` | pass | The valid approved-spec fixture exited 0. |
| `@AC-3` | pass | The invalid fixture exited non-zero and named `@AC-1` and the one-When rule. |
| `@AC-4` | pass | The invalid fixture exited non-zero and named the scenario missing an `@AC-n` tag. |
| `@AC-5` | pass | The invalid fixture exited non-zero and named `tenant` and the glossary term `Organization`. |
| `@AC-6` | **fail** | The locked untested fixture is rejected, but a held-out fixture whose only `@AC-1` reference is a block-commented `test(...)` call exited 0 and reported `1 tests`. |
| `@AC-7` | pass | The orphan fixture exited non-zero and named its file and `@AC-9`. |
| `@AC-8` | pass | The accepted RED proof recorded the base SHA, runner version and hashes. |
| `@AC-9` | pass | The already-green test was refused and no lock was written. |
| `@AC-10` | pass | The setup-error fixture was refused and identified its failing Given setup. |
| `@AC-11` | pass | The changed locked test was refused and its path was named. |
| `@AC-12` | pass | A superseded scenario with its replacement test exited 0. |
| `@AC-13` | pass | The test-author worktree contained the permitted spec and acceptance paths, excluded product paths and history, and printed the start command. |
| `@AC-14` | pass | Role check refused an implementer commit that changed acceptance tests and named the commit, role and path. |
| `@AC-15` | pass | Role check refused and named the commit missing a Role trailer. |
| `@AC-16` | pass | Role check refused two role commits sharing one session and named both commits and the session. |
| `@AC-17` | pass | A configured same-family Tier 2 fixture was refused and named the family and both commits. |
| `@AC-18` | pass | The generated scorecard contained the ten required entries and their required fields. |
| `@AC-19` | pass | The low mutation fixture failed and routed the mutation result to IMPL. |
| `@AC-20` | pass | The high mutation fixture passed while listing its two surviving mutants. |
| `@AC-21` | pass | The packet printed all eight review sections in the required order. |
| `@AC-22` | pass | Anti-cheat failed and named the added skip marker's file and line. |
| `@AC-23` | pass | With Docker unavailable, doctor exited non-zero and printed Docker plus `Fix: start Docker`. |
| `@AC-24` | pass | A Then step that threw without an assertion was refused and identified as not an assertion. |
| `@AC-25` | pass | A spec with no tests or lock exited 0 and reported state `approved`. |
| `@AC-26` | pass | An edited superseded test was refused with `a superseded test is replaced, not edited`. |
| `@AC-27` | pass | The scorecard reported the earlier scenario as retired and its replacement as run. |
| `@AC-28` | pass | A locked-test repair with an accepted dispute exited 0; the spec-level interpretation relative to ADR 0009 remains open with the maintainer. |
| `@AC-29` | pass | An unaccepted repair was refused and named the file and missing acceptance. |
| `@AC-30` | pass | Role check named the last implementer commit as unverified when the report named an earlier commit. |
| `@AC-31` | pass | Role check refused the other-spec commit and named the commit and both specs. |
| `@AC-32` | pass | A README-only maintainer branch exited 0 and reported kind `maintenance`. |
| `@AC-33` | pass | A maintainer scenario edit was refused and named the file and required spec pull request. |

Held-out `@AC-6` reproduction:

```text
$ aperture dev spec check 998-commented-test --only scenario-trace
COMMENTED_TEST_EXIT:0
specs/998-commented-test: state tested, 1 scenarios, 1 tests
```

The fixture contained no executable acceptance test, only:

```ts
/*
test("@AC-1 a scenario needs an executable test", async () => {});
*/
```

Expected: non-zero exit with `@AC-1` reported as having no acceptance test. Route: **IMPL**.

Additional evidence:

- `bazel test --config=ci --config=lint --build_tests_only=false //...`: 16 targets passed; imported JUnit reports contained 48 of 48 passing cases.
- `cargo clippy --workspace --all-targets --all-features`: passed; the generated Clippy SARIF contained no findings.
- Dependency policy: 0 errors and 4 warnings (unchecked platform-specific pnpm packages, unrecorded Maven licences, dynamic `sharp-libvips` LGPL linkage, and `caniuse-lite` CC-BY data).
- Anti-cheat on the branch: 0 hits. A held-out adversarial test detected `test-detection`, `self-comparison` and `suppression-without-reason`.
- Changed-line mutation sample: 20 generated mutants, 14 caught, 2 missed and 4 unviable; 14 of 16 viable mutants caught is 87.5%, above the Tier 2 threshold of 85%. The survivors replace acceptance discovery and the anti-cheat scan with empty successful results.
- `bazel build -c opt //apps/cli:aperture`: passed. The optimized binary's `dev --help` listed only `up`, `down`, `status` and `logs`.
- A stack started from no containers reached healthy state at `http://localhost:8080/`; `aperture dev doctor` then passed all probes.

## Try it

```bash
bazel build //apps/cli:aperture
bazel test --config=ci --config=lint --build_tests_only=false //...
ACCEPTANCE_APERTURE="$PWD/bazel-bin/apps/cli/aperture" ACCEPTANCE_SPEC=001-delivery-tooling \
  pnpm --dir tests/acceptance exec playwright test --project=001-delivery-tooling
bazel-bin/apps/cli/aperture dev verify spec 001-delivery-tooling \
  --json --base origin/impl/000-boot
bazel-bin/apps/cli/aperture dev doctor
```

## Unrequested changes

- `apps/cli/AGENTS.md` was rewritten beyond the requested product behavior.
- `rustfmt.toml` changes repository-wide formatting configuration and maps to no scenario.

Dependency lockfiles, generated Bazel repository hashes and workflow changes were read as delivery-tooling consequences. No unrequested service, API contract, schema or migration change was found.

## Changed expectations

- `specs/001-delivery-tooling/acceptance.lock` fixes 33 tests to base `b4ab1253fa5c944181b1cbb6ad1a888f075a3975`, Playwright 1.65.2 and the recorded harness hashes.
- Tier 1 and Tier 2 thresholds, dependency policy and review rules become grading inputs.
- Direct delivery dependencies now include `glob`, `regex`, `sha2`, `quick-xml`, `yaml-rust2`, `@cucumber/gherkin` and `@cucumber/messages`.
- The release CLI excludes `spec`, `role`, `verify` and `doctor`.
- No public contract, migration, schema or snapshot changed.

## Not verified

- `quality/roles.yaml` has `model_families: {}`. Role separation cannot place `claude-opus-5-5-high` or `gpt-5.6-sol-high`; the verifier did not edit the protected mapping.
- Branch protection is unset. The GitHub integration could not independently read the protection endpoint, and the verifier did not change repository settings.
- The maintainer has not resolved whether `@AC-28`'s accepted-dispute behavior is intended to supersede ADR 0009.
- The automated mutation scorecard reports `skip` because `tools/delivery/**` is outside the configured `**/domain/**` and `**/application/**` mutation scope. The 87.5% result above is a separate held-out sample.
- Maven licence metadata was not available to the dependency checker.
- The failing held-out test was not committed, as required for a failing verifier verdict.

## Where to read code

- `tools/delivery/src/acceptance.rs`: regex-based acceptance-test discovery responsible for the `@AC-6` failure.
- `tools/delivery/src/check.rs`, `scenarios.rs`, `red.rs`, `role.rs`, `verify.rs` and `anticheat.rs`: Tier 2 grader decisions.
- `tools/delivery/src/reports.rs`, `packet.rs`, `dependencies.rs` and `rules.rs`: report adapters, packet rendering and policy loading.
- `apps/cli/src/development.rs`, `main.rs` and `settings.rs`: CLI surface, release boundary and tooling-checkout configuration.
- `tests/acceptance/_harness/` and `tests/acceptance/001-delivery-tooling/`: protected harness and scenario evidence.
- `.github/workflows/delivery.yml` and `.github/workflows/ci.yml`: bootstrap behavior and delivery gates.
- `quality/dependencies.yaml`, `quality/review-rules.yaml` and `quality/thresholds.yaml`: protected policy.
- `Cargo.toml`, `Cargo.lock`, `pnpm-lock.yaml`, `MODULE.bazel` and `MODULE.bazel.lock`: new dependency surface.

## Scorecard and provenance

| Check | Status | Evidence / decision | Route |
| --- | --- | --- | --- |
| spec-check | pass | 0 findings | SPEC |
| scenario-trace | **fail** | A block-commented Playwright call is counted as the scenario's test | IMPL |
| acceptance-integrity | pass | 0 locked-test or harness findings | TEST |
| red-proof | pass | Locked RED evidence accepted | TEST |
| role-separation | fail | The empty model-family mapping prevents automated Tier 2 placement | MAINTAINER |
| anti-cheat | pass | 0 branch hits; held-out adversarial cases detected | IMPL |
| acceptance | pass | 33/33 once and 165/165 across five repeats | IMPL |
| unit | pass | 48/48 imported JUnit cases | IMPL |
| static analysis | pass | Clippy passed; dependency policy had 0 errors and 4 warnings | IMPL |
| mutation | skip / held-out pass | Configured scope excludes the changed package; held-out viable score 87.5% | IMPL |
| release boundary | pass | Optimized CLI omits the four development-only commands | IMPL |
| clean stack and doctor | pass | Stack started from nothing; all doctor probes passed | IMPL |

Failure routed to IMPL:

- `scenario-trace accepts a block-commented Playwright test call as executable: a fixture whose only @AC-1 reference was inside /* ... */ exited 0 and reported "1 tests"; it must exit non-zero and report @AC-1 has no acceptance test.`

Provenance:

- Verified implementer commit: `89446e54379e325a789a5584f57ee95b19afe623`.
- Base: `b4ab1253fa5c944181b1cbb6ad1a888f075a3975`.
- Environment: clean Linux x86_64 clone; Rust 1.100.1, Bazelisk 1.31.0, Bazel 9.3.3, Node 22.23.5, pnpm 10.33.4 and Docker 29.1.3.
- Verifier: Cursor, `gpt-5.6-sol-high`, session `e3d0be4d-bcd0-47d8-9386-706ef0090c47`.
- Automated verifier CI is recorded in the pull-request packet after every job on the verifier commit reaches a terminal state.
