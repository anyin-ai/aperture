# Verification: spec 001 delivery tooling

Last implementer commit: `4b67d274f6f8afaa30af4b6f15a25c80b44af21c`

## 1. Outcome

Developers can scaffold and check a spec, prove and lock RED tests, prepare an isolated role directory, check delivery commits, read a scorecard and review packet, and diagnose missing development prerequisites. The maintainer receives evidence for all 33 scenarios and must read the Tier 2 bootstrap changes in full.

**Scenario verdict: PASS.** All 33 locked acceptance tests passed in three consecutive runs with retries disabled: 99 passes, zero failures, skips, errors or flakes.

## 2. Evidence per scenario

Each row passed in all three runs. Evidence comes from the matching locked Playwright test against the CLI built in the clean clone, plus the held-out checks noted below.

| Scenario | Then | Observed |
| --- | --- | --- |
| AC-1 | The next numbered folder exists and contains the required spec and plan headings. | `spec new` created `specs/006-brand-catalog` with both documents and their required headings. |
| AC-2 | A well-formed spec exits 0. | `spec check good` exited 0. |
| AC-3 | Two Whens cause a nonzero exit naming the tag and `exactly one When`. | The fixture returned nonzero and named AC-1 and `exactly one When`. |
| AC-4 | A missing tag causes a nonzero exit naming the title and tag. | Output named `Greeting without a tag` and the required AC tag. |
| AC-5 | A banned term causes a nonzero exit naming the term and its glossary replacement. | Output named `tenant` and suggested `Organization`, as the fixture asserts. |
| AC-6 | A missing acceptance test causes a nonzero exit naming AC-2. | The fixture named AC-2 as missing. The held-out check rejected block-commented, line-commented and template-literal call text, then passed with an executable test. |
| AC-7 | An orphan test causes a nonzero exit naming its file and tag. | The fixture named the orphan test and AC-9. |
| AC-8 | Proven RED tests lock successfully, with file hashes, base, harness hash and runner version. | `spec lock red` exited 0; the test read the resulting lock and checked each field against the fixture. |
| AC-9 | An already-green test is named and refused without writing a lock. | The fixture returned nonzero and left `acceptance.lock` absent. |
| AC-10 | A setup failure is refused, naming the test and failing step. | The command returned nonzero and named the failing Given. |
| AC-11 | A changed locked test is named and refused. | `spec check tampered` returned nonzero and identified the changed file. |
| AC-12 | A superseding spec with a replacement and recorded retirement passes. | `spec check superseder` exited 0. |
| AC-13 | The test-author directory has specs and tests, excludes apps, services and their history, and prints an agent start line. | The test checked the exported paths, the absence of the excluded content and history, and the printed command. |
| AC-14 | A commit outside its role's paths is refused, naming the commit, role and path. | The report named the implementer commit and the acceptance file it could not write. |
| AC-15 | A commit without a Role trailer is refused and named. | Role check returned nonzero with the offending commit. |
| AC-16 | Two roles sharing a session are refused, naming both commits and the session. | The role report included the shared session and both commits. |
| AC-17 | A Tier 2 verifier from the implementer's model family is refused, naming the family and both commits. | The repaired fixture passed with the populated repository map. Held-out commits using the unchanged map refused Claude aliases with both commit IDs and accepted Claude versus GPT with zero findings. |
| AC-18 | `verification.json` contains one entry per check with status, metric, threshold, evidence, rerun and route. | The test checked the exact ten check IDs and each entry's required fields. |
| AC-19 | A mutation metric below threshold fails and is routed to IMPL. | The low-mutation fixture returned nonzero and the failing entry named IMPL. |
| AC-20 | Four mutants with two survivors pass and list both survivors. | The fixture exited 0 and listed two survivors. |
| AC-21 | The review packet has eight sections in order and says `none` under Not verified. | The generated fixture packet matched the heading order and reported `none`. |
| AC-22 | A new skip marker fails anti-cheat with its file and line. | The fixture scorecard's anti-cheat entry failed with the changed test location. |
| AC-23 | With Docker unavailable, doctor exits nonzero and names the fix. | An unavailable Docker socket produced `Docker:` and `Fix: start Docker`. |
| AC-24 | A harness error inside Then is refused, naming the test and saying it is not an assertion. | The fixture returned nonzero with the test and the non-assertion diagnostic. |
| AC-25 | An approved spec with no tests or lock exits 0 and reports `approved`. | The fixture returned the approved state without a trace failure. |
| AC-26 | An edited superseded test is refused with guidance to replace it. | The fixture returned nonzero and reported `a superseded test is replaced, not edited`. |
| AC-27 | The earlier test is listed as retired by the superseding spec, and its replacement as run. | The acceptance scorecard identified the retirement, superseder and replacement execution. |
| AC-28 | A repair with an accepted dispute exits 0. | The test independently confirmed the file's hash differed from the lock. The held-out check switched its dispute to open and added a different accepted dispute; the original file was then refused. |
| AC-29 | A repair without acceptance is refused, naming the file and missing acceptance. | `spec check tampered` returned nonzero with the changed file and the missing acceptance. |
| AC-30 | Stale verification is refused, naming the unverified implementer commit. | The fixture named its newer implementer commit. The real branch preflight also rejected the old verification SHA. |
| AC-31 | A commit for a different spec is refused, naming the commit and both specs. | The output named the offending commit and the `other` and `001` spec labels. |
| AC-32 | A README-only maintenance pull request exits 0 and reports `maintenance`. | The fixture passed with `Role: maintainer` and no Spec trailer. |
| AC-33 | A maintenance scenario edit is refused, naming the file and required spec pull request. | The fixture returned nonzero and identified the edited spec and required PR kind. |

The held-out role check also refused a verifier commit missing its Agent trailer and named the exact commit.

## 3. Try it

From a development checkout:

```bash
./aperture dev spec check 001-delivery-tooling
./aperture dev spec check --all
./aperture dev role check --base origin/main
./aperture dev verify branch --base origin/main
./aperture dev verify dependencies
ACCEPTANCE_SPEC=001-delivery-tooling pnpm --dir tests/acceptance exec playwright test --retries=0
```

## 4. Unrequested changes

Verifier judgment: `rustfmt.toml` sets the repository-wide Rust formatting edition; it supports the build but maps to no scenario or plan line. No service code, API contract, migration or schema changes appear in the PR diff. Fixture-only ignore exceptions allow the plan's report inputs to be tracked while generated reports remain ignored.

## 5. Changed expectations

- The maintainer-approved AC-17 repair is recorded in `specs/001-delivery-tooling/disputes.md`. Its new test hash, `3248e663df12291dff986a12db7d166fe1a6c8013502f25c49b3a2046cb49bf0`, matches the lock. An independent SHA-256 comparison matched all 100 test, harness and support entries.
- Merged [PR #34](https://github.com/anyin-ai/aperture/pull/34) clarified ADR 0009: `spec check` accepts the waiver for the disputed test; human review of a repair PR is responsible for renewed RED proof and the lock rewrite. AC-28 tests the waiver. Spec 001 retains the documented bootstrap RED exemption.
- `quality/thresholds.yaml` introduces the planned Tier 2 settings: 85% of mutants from ten mutants in domain/application scope, zero new flakes, a verifier from another model family, and a human code read.
- No production snapshots, migrations or API contracts changed.

## 6. Not verified

- The dependency check could not read licence metadata for 32 uninstalled pnpm packages or Java licences absent from `maven_install.json`. It also warned that the installed Sharp libvips package requires dynamic linking and that `caniuse-lite` is allowed as data.
- The Tier 2 human code read is a maintainer gate. The mutation threshold does not cover `tools/delivery/`, and this PR has no changed files under the configured domain/application scope. The separate mutation sample below exercised the library unit tests only.
- The full spec 001 RED proof at current `main` is exempt under ADR 0009. CI logged a mismatch between the lock base and current `main` and downgraded it to a bootstrap warning. The RED success and refusal behaviors were verified independently through AC-8, AC-9, AC-10 and AC-24.

## 7. Where to read code

- `tools/delivery/src/check.rs`, `typescript.rs`, `scenarios.rs`, `scenarios.cjs`: test trace and parsing boundaries, lock integrity, per-file dispute decisions and the adopted Gherkin parser.
- `tools/delivery/src/role.rs`, `git.rs`, `rules.rs` and base revision `quality/roles.yaml`: role and path enforcement, Git trailers, the verified SHA and model-family matching.
- `tools/delivery/src/red.rs`, `lock.rs`, `acceptance.rs` and `tests/acceptance/_harness/`: when a failure counts as RED, what gets locked, and which tests run.
- `tools/delivery/src/anticheat.rs`, `dependencies.rs`, `verify.rs`, `reports.rs` and `packet.rs`: failure detection, dependency-policy decisions, report adapters and routing.
- `.github/workflows/delivery.yml`, `.github/workflows/ci.yml`, `apps/cli/BUILD.bazel` and `apps/cli/src/development.rs`: merge-base trust boundary and bootstrap exception, required versus pending acceptance tests, development-only CLI and new dependencies.

## 8. Scorecard and provenance

- Base and clean-clone merge base: `bb71d38ab4d81939488a9e56f4afb713946e68fe`. `git merge-base --is-ancestor origin/main HEAD` exited 0.
- Local environment: macOS arm64, Bazel 9.3.3, Rust 1.100.1, Node 24.22.1, pnpm 10.33.4, Playwright 1.65.2, Docker 29.8.2.
- `bazel test --config=ci --config=lint //...`: 16/16 targets passed. `bazel run --config=ci //:format.check`: passed.
- Both spec checks exited 0. The scoped check reported `state delivered, 33 scenarios, 33 tests`; the all-spec check reported six specs with no findings.
- `verify branch --base origin/main` exited 0, with 0 anti-cheat hits. `verify dependencies` exited 0, with 0 errors and 4 warnings. Clippy also exited 0 with no diagnostics.
- Dependency adoption: the built Rust libraries (`glob`, `quick-xml`, `regex`, `sha2`, `spdx`, `yaml-rust2`) and the Cucumber packages (`gherkin`, `messages`) have MIT and/or Apache-2.0 licensing, releases dated July–December 2026, and upstream commits dated October–December 2026. Registry ownership showed multiple maintainers or organization backing for the Rust packages; Cucumber backs its parser and messages projects. Bazel and Playwright exercised these dependencies through the supported entry points.
- `bazel build --config=ci -c opt //apps/cli:aperture` passed; the optimized CLI's `dev --help` exposed `up`, `down`, `status` and `logs` and omitted the four development tooling commands.
- `./aperture dev verify spec 001-delivery-tooling --base origin/main --json`: overall `pass`, nine passing checks and one mutation skip. Its input included the Playwright JUnit, Bazel JUnit (48/48 test cases), Clippy SARIF and the separate mutation report. The scorecard's RED entry checks lock provenance under the bootstrap exemption; it is not evidence that the full suite was rerun RED.
- Cargo Mutants 27.1.0, filtered to changed lines in dispute acceptance, block-comment parsing and role/model-family checks: 24 mutations, 16 caught, 2 timed out, 6 survived the library unit tests. The six survivors replace `delivery` or `family` in `tools/delivery/src/role.rs`; the CLI acceptance and held-out checks separately exercise the observable role outcomes. The sample is advisory and does not change `quality/thresholds.yaml`.
- Three Playwright runs at `--retries=0`: 33/33 in 8.9 s, 33/33 in 8.4 s, and 33/33 in 7.9 s. Each JUnit report records 33 cases, 0 failures, 0 skipped and 0 errors.
- `gh pr checks 25` on the implementer SHA: 15 passed, one failed. [GitHub CI 48215916255](https://github.com/anyin-ai/aperture/actions/runs/48215916255) passed; Playwright reported 41 required tests passed and the nonblocking pending project had no tests. [CodeQL 48215911115](https://github.com/anyin-ai/aperture/actions/runs/48215911115) and [BuildBuddy 20057014-a4d6-40ac-be4d-ed756cc916ea](https://aperture.buildbuddy.io/invocation/20057014-a4d6-40ac-be4d-ed756cc916ea) passed.
- [Delivery 48215916310](https://github.com/anyin-ai/aperture/actions/runs/48215916310) ran the bootstrap grader. Trace, integrity, dependencies and anti-cheat passed; RED emitted the documented bootstrap warning. The sole failed check was the [role-separation job](https://github.com/anyin-ai/aperture/actions/runs/48215916310/job/148004682764), which reported exactly the stale verification SHA corrected by this document.
- Spec-author trailers: Claude Code / `claude-fable-5-2`. Implementer trailers: Cursor / `claude-opus-5-5-high` and OpenCode / `openrouter/google/gemini-4-neon`; bootstrap test authorship is part of the implementer history. Earlier verifier trailers: Cursor / `gpt-5.6-sol-high` and `gpt-5.6-sol`. This verifier: OpenCode / `openai/gpt-6.2-sol-fast`, session `55959fef-140e-4730-8f09-42e8cf11b9d5`.
