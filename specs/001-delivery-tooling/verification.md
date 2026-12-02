# Verification: spec 001 delivery tooling

Verdict: **PASS for all 33 scenarios. The pull request is not merge-ready until the maintainer-owned model-family mapping lets role-separation run.**

Last implementer commit: `32daf28d91a54327a750c36ff5d3bbfe8f8c055f` (verified).

The last substantive implementation commit is `0e703335ab51fbb1affb0bcf0ec3263b4776efc6`; `32daf28d91a54327a750c36ff5d3bbfe8f8c055f` is the empty CI re-run commit above it.

## Outcome

The developer can scaffold and check specs, prove and lock RED acceptance tests, start and police role work, generate a scorecard and review packet, run dependency and anti-cheat checks, and diagnose missing local prerequisites.

All 33 locked acceptance tests passed five consecutive runs: 165 of 165 executions with no flakes. The previous `@AC-6` failure is fixed: the held-out test rejects block-commented, line-commented and template-literal `test(...)` text, then accepts the same scenario after an executable test is added.

## Evidence per scenario

| Scenario | Verdict | Observable evidence |
| --- | --- | --- |
| `@AC-1` | pass | `spec new` created the next numbered folder and the required spec and plan headings. |
| `@AC-2` | pass | The well-formed fixture exited 0. |
| `@AC-3` | pass | The two-When fixture exited non-zero and named `@AC-1` and `exactly one When`. |
| `@AC-4` | pass | The missing-tag fixture exited non-zero and named the scenario and missing tag. |
| `@AC-5` | pass | The banned-word fixture named `tenant` and the glossary replacement `Organization`. |
| `@AC-6` | pass | The locked fixture named `@AC-2` as untested. Held-out comments and a template literal did not count as tests; an executable call did. |
| `@AC-7` | pass | The orphan fixture named its test file and `@AC-9`. |
| `@AC-8` | pass | `spec lock --check` proved all 33 tests RED at `b4ab1253fa5c944181b1cbb6ad1a888f075a3975` and matched the lock. |
| `@AC-9` | pass | The already-green test was refused and no lock was written. |
| `@AC-10` | pass | The setup-error test was refused and its failing Given step was named. |
| `@AC-11` | pass | The changed locked test was refused and its path was named. |
| `@AC-12` | pass | The superseding fixture with a replacement test exited 0. |
| `@AC-13` | pass | The test-author directory contained the permitted spec and acceptance paths, excluded product paths and history, and printed the agent start line. |
| `@AC-14` | pass | Role check refused an implementer commit touching an acceptance test and named the commit, role and path. |
| `@AC-15` | pass | Role check refused and named the commit without a Role trailer. |
| `@AC-16` | pass | Role check refused two roles sharing one session and named both commits and the session. |
| `@AC-17` | pass | The configured same-family Tier 2 fixture was refused and named the family and both commits. |
| `@AC-18` | pass | The fixture scorecard contained every required entry and field. |
| `@AC-19` | pass | The low mutation fixture failed and routed the entry to IMPL. |
| `@AC-20` | pass | The below-minimum fixture passed while listing both surviving mutants. |
| `@AC-21` | pass | The generated packet printed all eight sections in the required order and `Not verified` said `none`. |
| `@AC-22` | pass | The skip-marker fixture failed and named the file and line. |
| `@AC-23` | pass | With Docker unavailable, doctor exited non-zero and printed Docker and `Fix: start Docker`. |
| `@AC-24` | pass | A thrown Then step was refused and reported as not an assertion. |
| `@AC-25` | pass | A spec with no tests or lock exited 0 and reported `approved`. |
| `@AC-26` | pass | An edited retired test was refused with `a superseded test is replaced, not edited`. |
| `@AC-27` | pass | The scorecard listed the earlier scenario as retired and the replacement as run. |
| `@AC-28` | pass | A locked-test repair with an accepted dispute exited 0. |
| `@AC-29` | pass | An unaccepted repair was refused and named the file and missing acceptance. |
| `@AC-30` | pass | Role check named the last implementer commit when verification named an earlier one. |
| `@AC-31` | pass | Role check refused the other-spec commit and named the commit and both specs. |
| `@AC-32` | pass | A README-only maintainer branch exited 0 and reported `maintenance`. |
| `@AC-33` | pass | A maintainer scenario edit was refused and named the file and required spec pull request. |

Additional evidence:

- `tests/verifier/001-delivery-tooling/scenario-trace-boundaries.sh` passed against the built CLI.
- `aperture dev spec check --all --only scenario-trace` reported 33 scenarios and 33 tests for spec 001.
- `aperture dev spec check --all --only acceptance-integrity` passed.
- `aperture dev verify branch --base origin/impl/000-boot` passed with 0 anti-cheat hits.
- `cargo clippy --workspace --all-targets --all-features` passed; generated SARIF contained 0 errors.
- Dependency policy reported 0 errors and 4 warnings: 32 platform-specific pnpm packages were not installed, Maven licences were absent, `sharp-libvips` requires dynamic linking, and `caniuse-lite` must ship as data.
- A deterministic changed-line mutation sample ran 20 mutants: 17 caught, 1 missed and 2 unviable. The viable score was 94.4%, above the Tier 2 threshold of 85%. The survivor replaced `anticheat::run` with an empty successful result.
- `bazel build -c opt //apps/cli:aperture` passed; optimized `dev --help` listed only `up`, `down`, `status` and `logs`.
- The complete local Bazel run passed 15 of 16 targets. `//services/core-api:health_test` could not run because this clean environment has no Docker socket; the remote build-and-test job at the verified implementer head passed.

## Unrequested changes

- `rustfmt.toml` changes repository-wide formatting configuration and maps to no scenario or plan line.

No unrequested service, contract, schema or migration change was found. The `apps/cli/AGENTS.md` changes describe the planned development-only command boundary and its checks.

## Not verified

- A clean Docker stack and the Testcontainers health test were not run locally because Docker is unavailable in this environment. Remote CI passed build-and-test at the verified implementer head.
- `quality/roles.yaml` has `model_families: {}`. Role separation cannot classify the implementer or verifier models. This is the instructed maintainer item; the verifier did not edit it.
- Maven licence metadata is absent from `maven_install.json`.
- The configured mutation scope includes only `**/domain/**` and `**/application/**`, so the automated mutation scorecard skips `tools/delivery/**`. The held-out changed-line sample above covered the grader code.

## Scorecard and provenance

| Check | Status | Evidence | Route |
| --- | --- | --- | --- |
| spec-check | pass | 0 findings | SPEC |
| scenario-trace | pass | 0 findings; held-out comment/string boundaries passed | TEST |
| acceptance-integrity | pass | 0 findings | TEST |
| red-proof | pass | 33 tests proved RED and the lock matched | TEST |
| role-separation | fail | Empty `model_families` prevents model placement | Automated entry: IMPL; instructed owner: MAINTAINER |
| anti-cheat | pass | 0 hits | IMPL |
| acceptance | pass | 33/33 once; 165/165 across five runs | IMPL |
| unit | pass / environment-limited | Changed Rust test reports passed; full local run was 15/16 because Docker was absent | IMPL |
| static analysis | pass | Clippy 0 errors; dependency policy 0 errors and 4 warnings | IMPL |
| mutation | automated skip / held-out pass | Scope excludes the grader; held-out viable score 94.4% | IMPL |
| release boundary | pass | Optimized CLI excludes all four delivery commands | IMPL |

The automated role-separation failure is routed to IMPL by `verification.json`, but its cause is the maintainer-owned empty mapping:

```text
error[role-separation] commit 32daf28d91a5 names the model "claude-opus-5-5-high", which has no family; add it to model_families in quality/roles.yaml
error[role-separation] commit bdc83bac0b35 names the model "gpt-5.6-sol-high", which has no family; add it to model_families in quality/roles.yaml
```

Provenance:

- Verified implementer head: `32daf28d91a54327a750c36ff5d3bbfe8f8c055f`.
- Verified substantive implementation: `0e703335ab51fbb1affb0bcf0ec3263b4776efc6`.
- Base: `b4ab1253fa5c944181b1cbb6ad1a888f075a3975`.
- Environment: clean Linux x86_64 clone; Rust 1.100.1, Bazelisk 1.31.0, Bazel 9.3.3, Node 22.23.5 and pnpm 10.33.4; Docker unavailable.
- Local verification run: `9221e6f1-84f0-4715-bcf5-efe89620d4fc`.
- Verifier: Cursor, `gpt-5.6-sol`, session `9221e6f1-84f0-4715-bcf5-efe89620d4fc`.
