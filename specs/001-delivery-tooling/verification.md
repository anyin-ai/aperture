# Verification: spec 001 delivery tooling

Verdict: **FAIL. @AC-8 fails a held-out provenance check; seven additional implementation failures violate the plan and delivery gates.**

Last implementer commit: e1eb95f9583e21758ec64e8f12c8931331ec8f57 (verified).

## Outcome

A developer can exercise all 33 requested examples, but the delivery is not safe to use as the grader for later specs. A forged RED-proof base or runner passes `spec lock --check`; ordinary release builds retain development commands; maintenance trailers can bypass spec delivery for product code; stale or incomplete reports can produce successful scorecards and packets; Scenario Outline failures can be hidden; failed replacement tests do not fail acceptance; and equal-count assertion weakening evades anti-cheat. The automated Tier 2 role-separation gate also cannot establish the verifier/implementer model-family distinction until a maintainer populates `quality/roles.yaml`, and the planned branch protection is not configured.

## Evidence per scenario

`reports/acceptance/001-delivery-tooling.xml` records 33 of 33 scenarios passing. The same 33 tests passed five consecutive runs with Playwright 1.65.2 and no retries.

| Scenario | Verdict | Observable evidence                                                                                                                     |
| -------- | ------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| @AC-1    | pass    | The command created `specs/006-brand-catalog/spec.md` and `plan.md` with every required heading.                                        |
| @AC-2    | pass    | The good fixture exited 0.                                                                                                              |
| @AC-3    | pass    | The two-When fixture exited non-zero and named `@AC-1` and “exactly one When”.                                                          |
| @AC-4    | pass    | The untagged fixture exited non-zero and named its scenario and missing `@AC-n`.                                                        |
| @AC-5    | pass    | The banned-word fixture exited non-zero and named `tenant` and `Organization`.                                                          |
| @AC-6    | pass    | The untested fixture named `@AC-2` as having no acceptance test.                                                                        |
| @AC-7    | pass    | The orphan fixture named its test file and `@AC-9`.                                                                                     |
| @AC-8    | fail    | The example records the fields, but `--check` ignores lock `base`, `runner`, `version` and `spec`; forged provenance is accepted.       |
| @AC-9    | pass    | The already-green fixture was refused, named the passing test and wrote no lock.                                                        |
| @AC-10   | pass    | The setup-error fixture was refused and named the test and failing Given step.                                                          |
| @AC-11   | pass    | The tampered fixture was refused and named the changed file.                                                                            |
| @AC-12   | pass    | The superseding fixture with a replacement test exited 0.                                                                               |
| @AC-13   | pass    | The test-author export contained specs and acceptance tests, omitted apps/services and their history, and printed the agent start line. |
| @AC-14   | pass    | Role check refused the implementer commit and named its SHA, role and acceptance-test path.                                             |
| @AC-15   | pass    | Role check refused and named the commit without a Role trailer.                                                                         |
| @AC-16   | pass    | Role check named both commits and their shared session.                                                                                 |
| @AC-17   | pass    | A configured same-family Tier 2 fixture was refused and named the family and both commits.                                              |
| @AC-18   | pass    | `verification.json` contained all ten checks and every required entry field.                                                            |
| @AC-19   | pass    | The low-mutation fixture failed and routed its mutation entry to IMPL.                                                                  |
| @AC-20   | pass    | Four mutants were not gated and the two survivors were listed.                                                                          |
| @AC-21   | pass    | The packet printed all eight sections in order and “Not verified” said `none`.                                                          |
| @AC-22   | pass    | The anti-cheat entry failed and named the added skip marker’s file and line.                                                            |
| @AC-23   | pass    | With Docker unavailable, doctor exited non-zero and printed Docker plus `Fix: start Docker`.                                            |
| @AC-24   | pass    | A thrown Then-step error was refused and identified as not an assertion.                                                                |
| @AC-25   | pass    | A spec with no tests or lock exited 0 and printed state `approved`.                                                                     |
| @AC-26   | pass    | An edited superseded test was refused with “a superseded test is replaced, not edited”.                                                 |
| @AC-27   | pass    | The scorecard listed the earlier scenario as retired by the superseder and its replacement as run.                                      |
| @AC-28   | pass    | A locked-test repair with an accepted dispute exited 0.                                                                                 |
| @AC-29   | pass    | An unaccepted repair was refused and named the file and missing acceptance.                                                             |
| @AC-30   | pass    | Role check named the last implementer commit as unverified when verification named an earlier commit.                                   |
| @AC-31   | pass    | Role check refused the other-spec commit and named the commit and both specs.                                                           |
| @AC-32   | pass    | A README-only maintainer branch exited 0 and printed kind `maintenance`.                                                                |
| @AC-33   | pass    | A maintainer scenario edit was refused and named the file and required spec pull request.                                               |

Additional evidence:

- `cargo test -p aperture-delivery -p aperture-cli`: 83 tests passed.
- `cargo clippy -p aperture-delivery -p aperture-cli --all-targets -- -D warnings`: passed.
- `cargo build -p aperture-cli --no-default-features`: passed and omitted the delivery commands; the normal release build still enables them by default.
- Anti-cheat scan: 0 hits; every added-line hit was read.
- Changed-line mutation sample: cargo-mutants 27.1.0 tested 30 generated mutants in two deterministic shards; 22 of 25 viable mutants were caught (88.0%), above the Tier 2 threshold of 85%. Three survivors were listed:
  - `tools/delivery/src/acceptance.rs:66`: replacing acceptance-test discovery with an empty result.
  - `tools/delivery/src/anticheat.rs:39`: replacing the repository anti-cheat scan with an empty result.
  - `tools/delivery/src/anticheat.rs:92`: replacing the added-line scope conjunction with a disjunction.
- GitHub CI run 46970470573 passed at the verified implementer commit, including build/lint/test, formatting, vulnerability scan, secret scan, Compose validation and acceptance.
- GitHub CI run 46972465707 passed at verifier commit `3585e631a70f`: the required project passed 41/41 tests, including all 33 spec 001 tests. Its pending project contained no tests and emitted `Error: No tests found` with exit 1 under the workflow’s non-binding `continue-on-error` step.
- Delivery run 46972465735 reached terminal status with scenario-trace, acceptance-integrity, RED-proof and anti-cheat passing. The `role-separation` check failed with ten unknown-family findings: nine for `claude-opus-5-5-high` and one for `gpt-5.6-sol-high`. Across both workflows, 1 of 11 checks failed: `role-separation`.
- Held-out code-path review and release execution found these IMPL failures:
  1. **@AC-8 / RED provenance:** `tools/delivery/src/red.rs:283-288` compares only tests, retirements, harness and support. A changed lock `base`, `runner`, `version` or `spec` passes `spec lock --check`. `red.rs:170-205` runs the configured acceptance binary rather than building or selecting the requested `--base`, while `red.rs:341-352` records that base as provenance.
  2. **Release boundary:** `cargo build -p aperture-cli --release` succeeded, and `target/release/aperture dev --help` listed `spec`, `role`, `verify` and `doctor`. `apps/cli/Cargo.toml` enables `development` by default and the Bazel target always enables it, contrary to the plan’s release-build boundary.
  3. **Maintenance bypass:** `tools/delivery/src/role.rs:212-255` derives pull-request kind from Role trailers. The maintainer role may write product code, so a product change labelled `Role: maintainer` can pass without a spec even though the plan says kind comes from changed paths.
  4. **Incomplete or stale scorecards:** missing acceptance, unit, SARIF and mutation reports become `skip`, and skip does not fail the scorecard. `verify --packet` reuses any existing `verification.json` without checking its commit or base. Mutation filtering covers matching paths, not changed lines.
  5. **Scenario Outline evidence:** `tools/delivery/src/verify.rs:438-456` uses only the first matching JUnit case, so a later failed example row can be hidden.
  6. **Retired replacement gate:** `verify.rs:449-489` computes acceptance status only from non-retired original scenarios; a missing or failed replacement is evidence but does not fail the entry.
  7. **Assertion weakening:** anti-cheat compares removed and added assertion counts per file. Replacing a meaningful assertion with an equal-count self-comparison evades both weakened- and trivial-assertion rules.
  8. **Dependency policy:** `quality/dependencies.yaml` declares licence, ban and one-version rules, but no implemented check enforces them.

## Try it

```bash
cargo build -p aperture-cli
pnpm install --frozen-lockfile --filter @aperture/acceptance
target/debug/aperture dev spec check 001-delivery-tooling
ACCEPTANCE_APERTURE="$PWD/target/debug/aperture" ACCEPTANCE_SPEC=001-delivery-tooling \
  pnpm --dir tests/acceptance exec playwright test --project=001-delivery-tooling
target/debug/aperture dev verify spec 001-delivery-tooling --json --base origin/impl/000-boot
target/debug/aperture dev doctor
```

## Unrequested changes

- `apps/cli/AGENTS.md` adds historical implementation prose rather than only ownership, check commands or an unenforced rule.
- `rustfmt.toml` changes repository-wide formatting configuration. It fixed the current edition mismatch but maps to no scenario or plan line.

No unrequested service, contract, schema or migration change was found.

## Changed expectations

- `specs/001-delivery-tooling/acceptance.lock` fixes 33 tests to base `b4ab1253fa5c944181b1cbb6ad1a888f075a3975`, Playwright 1.65.2 and the four harness hashes.
- New Tier 1 and Tier 2 thresholds, dependency policy and review rules become grading inputs.
- New direct delivery dependencies are `glob`, `regex`, `sha2`, `quick-xml`, `yaml-rust2`, `@cucumber/gherkin` and `@cucumber/messages`; their licences are allowed and their upstream projects meet the adoption bar.
- No public contract, migration, schema or snapshot changed.

## Not verified

- The base `impl/000-boot` has no `tools/delivery`, so the five delivery jobs build the grader from this pull request and are non-binding. This leaves trusted merge-base grading unverified: CI proves the submitted grader runs, not that an independent base grader would reject a bad delivery.
- The pending acceptance project had no tests after `verification.md` made spec 001 delivered. Its command exited 1 with `Error: No tests found`; `continue-on-error` kept the acceptance job green. Required acceptance did run and pass all delivered tests.
- Plan step 10 is unset. No required-check or code-owner branch protection currently enforces the delivery gates. This is a maintainer decision.
- `quality/roles.yaml` has `model_families: {}`. The role-separation scorecard therefore reports every `claude-opus-5-5-high` implementer commit, and after the verifier commit will report `gpt-5.6-sol-high`, as unknown-family findings. The actual models are from different families, but the automated Tier 2 check cannot place them. This is a maintainer decision; the verifier did not edit the protected mapping.
- The remaining 580 of 610 changed-line mutation candidates were not sampled; the required sample exceeded ten viable mutants.

## Where to read code

- `tools/delivery/src/check.rs`, `red.rs`, `role.rs`, `verify.rs` and `anticheat.rs`: the protected grader decisions.
- `tools/delivery/src/scenarios.rs`, `reports.rs`, `packet.rs` and `rules.rs`: parser, report adapters, packet rendering and rule loading.
- `apps/cli/src/development.rs`, `main.rs` and `settings.rs`: CLI surface, feature boundary and tooling-checkout configuration.
- `tests/acceptance/_harness/` and `tests/acceptance/001-delivery-tooling/`: protected harness and scenario evidence.
- `.github/workflows/delivery.yml` and `.github/workflows/ci.yml`: merge-base binding, bootstrap non-blocking behavior and gates.
- `quality/dependencies.yaml`, `quality/review-rules.yaml` and `quality/thresholds.yaml`: new protected policy.
- `Cargo.toml`, `Cargo.lock`, `pnpm-lock.yaml` and affected package manifests: new direct dependencies.

## Scorecard and provenance

| Check                | Status              | Evidence / decision                                                                  | Route      |
| -------------------- | ------------------- | ------------------------------------------------------------------------------------ | ---------- |
| spec-check           | pass                | 0 findings                                                                           | SPEC       |
| scenario-trace       | pass                | 33 scenarios, exactly one locked acceptance test each                                | TEST       |
| acceptance-integrity | pass                | 0 findings for locked test bytes and harness                                         | TEST       |
| red-proof            | fail                | Lock provenance fields are not compared; requested base is recorded but not selected | IMPL       |
| role-separation      | maintainer decision | Empty `model_families` prevents automated Tier 2 placement                           | MAINTAINER |
| anti-cheat           | fail                | Equal-count assertion weakening evades the scan                                      | IMPL       |
| acceptance examples  | pass                | 33/33, five consecutive runs, zero flakes                                            | IMPL       |
| scorecard and packet | fail                | Missing reports can skip successfully; packet can reuse a stale scorecard            | IMPL       |
| unit/static analysis | pass                | 83/83 local tests; Clippy and CI lint passed                                         | IMPL       |
| mutation sample      | pass                | 22/25 viable changed-line mutants caught, 88.0% ≥ 85%                                | IMPL       |
| release boundary     | fail                | Normal Cargo release and Bazel CLI builds include development commands               | IMPL       |
| maintenance boundary | fail                | A maintainer trailer can classify a product-code change as maintenance               | IMPL       |
| outline/retirement   | fail                | Later failed example rows and failed replacement tests do not fail acceptance        | IMPL       |
| dependency policy    | fail                | Declared bans, licences and one-version policy have no enforcing check               | IMPL       |
| branch protection    | maintainer decision | Plan step 10 unset                                                                   | MAINTAINER |

Failures routed to IMPL:

- `RED provenance is not verified: spec lock --check ignores acceptance.lock base, runner, version and spec, and --base does not select the tested product binary.`
- `Release builds retain aperture dev spec, role, verify and doctor although the plan requires release builds to compile them out.`
- `Role check trusts Role: maintainer to classify the pull request, so product code can bypass spec delivery.`
- `Missing reports can be skipped without failing verification, mutation scope is not limited to changed lines, and --packet can reuse a stale scorecard.`
- `Scenario Outline verification reads only the first matching JUnit case, and failed or missing retirement replacements do not fail acceptance.`
- `Anti-cheat assertion weakening can be bypassed by replacing a meaningful assertion with an equal-count weak assertion.`
- `Dependency policy is declarative only; no check enforces bans, licences or one-version-per-library.`

- Verified commit: `e1eb95f9583e21758ec64e8f12c8931331ec8f57`.
- Base: `b4ab1253fa5c944181b1cbb6ad1a888f075a3975`.
- Environment: local Linux x86_64, Rust 1.100.1, Node 22.23.5, pnpm 10.33.4; GitHub Actions Ubuntu 24.04.
- Implementer: Cursor, `claude-opus-5-5-high`, session `bc-60a5f27c-451a-56e4-b746-7ffcd7448946`.
- Verifier: Cursor, `gpt-5.6-sol-high`, session `bc-655332f8-d7ff-5d8e-9a57-081eac14ea3a`.
- Implementer CI: runs 46970470573 and 46970470680 at the verified implementer commit.
- Verifier CI: run 46972465707 passed all required jobs and 41/41 required acceptance tests; pending acceptance found no tests and exited 1 non-binding. Delivery run 46972465735 had one failed check, `role-separation`, with the empty model-family mapping text above.
