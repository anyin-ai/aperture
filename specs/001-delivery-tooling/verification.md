# Verification of Spec 001

Last implementer commit verified: `e32ae154b3ab8bf9306e7b235adaf9dd35fe3ad9`

## Outcome

**FAIL.** Developers can scaffold, validate and lock the supplied examples, prepare role directories and render scorecards and review packets. All 33 locked examples passed four runs each. The RED proof correctly distinguished the planned command’s output from unrelated fixture assertions in all held-out cases. The merged amendment adds seven scenarios with no tests, no verifier wrapper and no protected report manifest. The scorecard and the standalone dependency check now agree on three licence errors.

### Held-out RED proof checks (AC-8 and AC-10)

For each observation I created a new local copy of `007-red`. Its plan adds only `aperture dev frobnicate`. Given returned a fixture with status and output both set to `pending`. When called the planned command against a stand-in launcher that printed `unknown command` on stderr and exited 2. The test stored the result in `const output = await when(...)` unless the table specifies direct destructuring. Then asserted `expect(value).toBe("ready")` with the same step text in the spec and test. I committed the fixture locally before running `aperture dev spec lock red`.

| Then text | Value | Exit and lock | Judgment |
|---|---|---|---|
| the fixture status is ready | `fixture.status` | 1, no lock | Correct |
| the status of the fixture is ready | `fixture.status` | 1, no lock | Correct |
| the output of the fixture is ready | `fixture.output` | 1, no lock | Correct |
| the fixture status is ready for aperture dev frobnicate | `fixture.status` | 1, no lock | Fixed |
| a message says ready | `output.stdout` | 0, RED lock written | Correct |
| a message says ready | `fixture.status` | 1, no lock | Correct |
| a message says ready | `output.status` after shadowing output with fixture | 1, no lock | Correct |
| a message says ready | `output["stdout"]` | 0, RED lock written | Fixed |
| a message says ready | `stdout` from `const {stdout}=await when(...)` | 0, RED lock written | Correct |
| a message says ready | `stdout` from a later `const {stdout}=output` | 0, RED lock written | Fixed |
| the output says ready | `output.stdout.trim()` | 0, RED lock written | Fixed |

The indirect form now locks with the destructuring either immediately after When or inside Then. I repeated the comparison with the step “the command exits with status 0” and `expect(value).toBe(0)`. Direct `output.status`, direct destructuring, a later `const {status}=output`, and `const saved=output` with an assertion on `saved.status` all locked. The same assertion on the Given fixture’s status was rejected.

A chain of two constants leading to `output.stdout` also locked. Aliasing a fixture, destructuring its status, or shadowing the output name with the fixture before assigning an alias all produced `FAILS TOO EARLY` and left no lock. These are checks on specific expressions. General JavaScript data flow and arbitrary application behavior remain outside this evidence. No held-out tests are committed with a failing verdict.

### Dependency policy failure (IMPL)

The previous implementation `fc03c48` reported 101 static-analysis errors in the scorecard and three in the standalone dependency check. This revision resolves that discrepancy on macOS. Its detached snapshot links both the root and acceptance installations (`tools/delivery/src/verify.rs:451–499`). Both SARIF producers emitted zero findings. In a separate controlled archive, linking only the acceptance test installation reproduced 101 errors. Adding the workspace installation reduced that to three. The 98 extra “declares no SPDX licence” findings came from missing local metadata.

`aperture dev verify dependencies` exited 1 with three errors and zero warnings. The versions are already in the merge base. The new check makes the existing entries visible.

- `@img/sharp-wasm32@0.35.6` lacks the required dynamic-linking evidence.
- `caniuse-lite@1.0.30001829` lacks the required data-only evidence.
- `org.checkerframework:dataflow-nullaway:4.3.1` declares `GPL-2.0-only WITH Classpath-exception-2.0`, absent from the allow-list.

## Evidence per scenario

The first table covers the original 33 examples. The amendment follows separately. The local Playwright JUnit report recorded 33 tests, zero failures, zero errors and zero skips in 26.80 seconds. Each row corresponds to one matching test title under `tests/acceptance/001-delivery-tooling/`. Three additional runs produced `99 passed` with retries disabled.

| Example | Verdict | Expected observation and test evidence |
|---|---|---|
| AC-1 | PASS | After 005, both template files existed in `006-brand-catalog` with all required headings. |
| AC-2 | PASS | Checking `good` exited 0. |
| AC-3 | PASS | Nonzero exit named AC-1 and “exactly one When”. |
| AC-4 | PASS | Nonzero exit named “Greeting without a tag” and the missing AC-n tag. |
| AC-5 | PASS | Exit 1 named “tenant” and recommended Workspace for the unit of data and permissions. |
| AC-6 | PASS | Nonzero exit identified AC-2 as having no acceptance test. |
| AC-7 | PASS | Nonzero exit identified AC-9 and `ac-9-greeting-in-french.spec.ts`. |
| AC-8 | PASS | Exit 0 wrote the test paths, matching SHA-256, main SHA, steps hash and Playwright version. |
| AC-9 | PASS | Refusal named the passing frobnicate test and left no lock. |
| AC-10 | PASS | The `setup-error` example exited nonzero naming the frobnicate test and “Given a checkout”. Held-out fixture observations were also refused. |
| AC-11 | PASS | Refusal named the changed locked greeting file. |
| AC-12 | PASS | The declared replacement and retirement in `superseder` exited 0. |
| AC-13 | PASS | Export had specs and acceptance tests, excluded apps and services from files and history, and printed the agent prompt. |
| AC-14 | PASS | Refusal named the commit, implementer and protected greeting test. |
| AC-15 | PASS | Refusal identified the commit with “no Role trailer”. |
| AC-16 | PASS | Refusal named both commit prefixes and `shared-session`. |
| AC-17 | PASS | Tier 2 refusal named both commit prefixes and `fixture-family`. |
| AC-18 | PASS | The generated JSON contained all ten checks in order with status, metric, threshold, evidence, rerun and route. |
| AC-19 | PASS | The below-threshold run exited nonzero with mutation as the sole failure, routed to IMPL. |
| AC-20 | PASS | Exit 0 listed both surviving mutants in `greeting.rs` on lines 4 and 6. |
| AC-21 | PASS | The eight headings matched AGENTS.md in order and Not verified contained “none”. |
| AC-22 | PASS | A new skip failed anti-cheat with the exact path and line. |
| AC-23 | PASS | With an unavailable Docker socket, doctor exited nonzero and advised starting Docker. |
| AC-24 | PASS | The harness throw was refused with the test name and “which is not an assertion”. |
| AC-25 | PASS | The approved-only fixture exited 0 with state “approved”. |
| AC-26 | PASS | Refusal said “a superseded test is replaced, not edited”. |
| AC-27 | PASS | The report retired good AC-1 by superseder and marked the replacement greeting-and-date test as run. |
| AC-28 | PASS | A changed hash with an accepted dispute exited 0. |
| AC-29 | PASS | Refusal named the changed file and said the dispute “is not marked accepted”. |
| AC-30 | PASS | Refusal identified the latest implementer SHA as unverified. |
| AC-31 | PASS | Refusal named the offending commit and both “001” and “other”. |
| AC-32 | PASS | README-only maintainer branch exited 0 with kind “maintenance”. |
| AC-33 | PASS | Refusal named `specs/001-good/spec.md` and required a spec pull request. |

Additional held-out checks rejected a missing persona, two personas, duplicate AC identifiers and zero When steps. Tier 2 fixture reports passed at 0/9, 9/10 and 17/20 mutants detected and failed at 8/10 and 16/20. Both existing verifier scripts passed.

Six concurrent test-author exports to distinct directories all succeeded. Of six concurrent exports to the same directory, one succeeded and five reported that the directory already existed. All seven exports retained their metadata and original spec and excluded apps and services. A clean fixture passed branch verification. An unstaged edit and the same staged edit both exited 1 naming the changed spec.

### Report evidence amendment

**The plan requires implementation to stop here.** The checkout supplies neither a verifier wrapper nor a manifest protected from the producer. No `report_set` field exists in `tools/delivery/src/verify.rs:284–293`. The report adapters read loose files, and the same local account controls the test outputs. I could replace the JUnit file and add a nested SARIF report after execution. No protected active record was available to invalidate, authenticate or compare. Separate temporary directories and content hashes alone cannot establish control over who can replace a record.

I exercised all four native producers. Real Playwright and Bazel JUnit and both linters' SARIF went into this checkout's ignored report directories. One additional cargo-mutants run against a pinned diff caught the `outline_row_id` mutant at `tools/delivery/src/verify.rs:107:5`. The native JSON records `outcomes` with `Success` and `CaughtMutant`. The adapter requires `schemaVersion` and `files` (`tools/delivery/src/reports.rs:873–880,938–982`). I found no trusted converter or producer verification for the intermediate input. A separate negative check copied the raw outcomes into a disposable mutation fixture. Verification exited 1 with “missing field `schemaVersion`”. The implementation checkout kept the raw result outside the adapter directories. No active run, converted mutation report or verifier evidence manifest was fabricated.

**Seven scenarios fail.** The trace reports no matching tests for all seven (TEST). The missing implementation and observed behavior below route to IMPL. The observations use isolated copies of the existing `good` fixture and are negative checks. Its own `lock.base` is the literal `fixture`, so its overall RED entry independently failed. I could not establish the passing wrapper preconditions or exercise every outline row. The individual report metrics below are still observable.

| Example | Verdict | Expected observation and evidence |
|---|---|---|
| AC-41 | FAIL | No wrapper to start a fresh run, preserve unrelated files and publish the producer manifest. No run ID was generated. |
| AC-42 | FAIL | Explicit `--reports` produced ten checks but no `report_set`, run ID, file list or digests. |
| AC-43 | FAIL | After advancing fixture HEAD with a README commit, verification credited the earlier unit XML as 3/3 passed under the new SHA. No producer SHA or stale-run diagnosis appeared. |
| AC-44 | FAIL | Replacing a passing XML file with different passing XML retained 3/3. An extra nested SARIF file increased warnings from one to two. Neither a digest mismatch nor an unexpected-file error was reported. Anti-cheat ran independently. |
| AC-45 | FAIL | After changing a unit result to failure, default packet mode retained the cached 3/3. Recomputing JSON showed 2/3. An explicit unbound copy also rendered a packet without an unbound diagnostic. The fixture's overall status was already fail. |
| AC-46 | FAIL | Local packet mode returned 1 and rendered eight headings with the RED waiver, but could not identify a fresh producer run for the verifier commit. |
| AC-47 | FAIL | No wrapper or controlled active record to invalidate on interruption. A first successful bound run was unavailable, so interruption rows could not execute. |

The branch check rejected unstaged and staged edits. A separate spec verification also rejected a staged change after I restored the working copy's bytes to HEAD. The report-root and merge-base arguments in the generated acceptance rerun were quoted even for an apostrophe in the directory name. After making the workspace dependencies available in the temporary fixture and disabling pnpm's pre-run install check, the generated command ran exactly two greeting tests, wrote new acceptance XML, linked the selected unit directory and preserved the original XML. It exited 1 because the fixture RED check failed.

## Try it

Run from a fresh clone at the verified commit. These commands reproduce local diagnostics only. They do not establish AC-41–47 provenance. I used the versions listed in section 8 and an already populated Cargo cache. The temporary tools directory supplied `clippy-sarif` 0.8.0 and `cargo-mutants` 27.1.0. If those binaries are already on PATH, omit the second export.

```sh
export DOCKER_HOST=unix:/private/tmp/aperture-red-no-docker.sock
export PATH="/private/tmp/aperture25.InWSxVNg/producer-tools/bin:$PATH"
cargo build --locked --offline -p aperture-cli --features development
export ACCEPTANCE_APERTURE="$PWD/target/debug/aperture"
pnpm install --frozen-lockfile --ignore-scripts --ignore-pnpmfile
cargo test --locked --offline -p aperture-cli -p aperture-delivery --features development
pnpm --dir tests/acceptance exec playwright test --project=required 001-delivery-tooling
pnpm --dir tests/acceptance exec playwright test --project=required 001-delivery-tooling --repeat-each=3 --workers=2 --reporter=list --output=../../test-results/repeat
```

Bazel 9.3.3 ran the five selected tests without test-result reuse in this new checkout. I staged only their JUnit XML.

```sh
bazel test --config=ci --config=lint --lockfile_mode=error --nocache_test_results //tools/delivery/... //apps/cli/... //tests/acceptance/...
mkdir -p reports/unit
for test in apps/cli/cli_test apps/cli/unit_test tools/delivery/delivery_test tests/acceptance/lint tests/acceptance/typecheck
do
  cp "bazel-testlogs/$test/test.xml" "reports/unit/${test##*/}.xml" || exit 1
done
```

Generate both SARIF files with ESLint 10.16.0 and Clippy. The formatter is installed under ignored build output.

```sh
npm install --prefix "$PWD/target/verifier-sarif" --ignore-scripts --no-audit --no-fund --legacy-peer-deps --package-lock=false @microsoft/eslint-formatter-sarif@3.1.0
mkdir -p reports/sarif
node node_modules/eslint/bin/eslint.js tests/acceptance --format "$(node -p "require.resolve('./target/verifier-sarif/node_modules/@microsoft/eslint-formatter-sarif')")" --output-file reports/sarif/eslint.sarif
cargo clippy --locked --offline -p aperture-cli -p aperture-delivery --features development --all-targets --message-format=json -- -D warnings >target/clippy.jsonl
clippy-sarif <target/clippy.jsonl >reports/sarif/clippy.sarif
```

Reproduce the separate native mutation probe on the changed file. This single mutant has no effect on the domain and application score. The raw output stays under `target/mutation-probe/mutants.out/`.

```sh
export CARGO_NET_OFFLINE=true
git diff --no-ext-diff origin/main...HEAD -- tools/delivery/src/verify.rs >target/verify.diff
cargo mutants -p aperture-delivery --in-diff target/verify.diff -f 'tools/delivery/src/verify.rs' -F 'replace outline_row_id .* with None' -o target/mutation-probe -j 1 -- --lib
```

Run the following checks separately. Nonzero exits are expected on this revision.

```sh
"$ACCEPTANCE_APERTURE" dev spec check 001
"$ACCEPTANCE_APERTURE" dev verify dependencies
"$ACCEPTANCE_APERTURE" dev verify spec 001 --json
"$ACCEPTANCE_APERTURE" dev verify spec 001 --packet
```

To reproduce the previous dependency discrepancy, compare identical tracked inputs before and after making the workspace installation visible to the snapshot. This is a diagnostic on a disposable archive.

```sh
sample="$(mktemp -d "$PWD/target/snapshot.XXXXXX")"
git archive HEAD | tar -xf - -C "$sample"
ln -s "$PWD/tests/acceptance/node_modules" "$sample/tests/acceptance/node_modules"
binary="$PWD/target/debug/aperture"
(
 cd "$sample"
 "$binary" dev verify dependencies >before.log 2>&1 || tail -1 before.log
)
ln -s "$PWD/node_modules" "$sample/node_modules"
(
 cd "$sample"
 "$binary" dev verify dependencies >after.log 2>&1 || tail -1 after.log
)
```

## Unrequested changes

Verifier judgment. The standalone `verify dependencies` command, sixth delivery CI check and versioned licence evidence extend the five named CI checks. The plan includes the dependency policy and the repository requires enforcement. Root `rustfmt.toml` also sets the edition globally. I found no service or contract changes.

## Changed expectations

The merged spec adds AC-41 through AC-47. The new policy files define review rules and licence checks, 70% and 85% mutation thresholds from ten mutants, and zero new flakes. The acceptance harness separates required from pending tests. Spec 001 adds a lock and records accepted bootstrap repairs in `disputes.md`. Spec and plan match the merge base. No public API, database migration or snapshot changed.

## Not verified

- No live stack or Spec 000 suite. Spec 001 runs local fixture repositories with no service changes. Docker unavailability was simulated with a nonexistent socket.
- No repository-wide CI, remote workflow verdicts, branch protection, secret or vulnerability scans, or human approval. PR 25 explicitly uses an advisory PR-built grader because the merge base lacks this tooling.
- No converted mutation score or full changed-file mutation run. The scorecard found no changed domain or application files in scope. The native one-mutant probe is separate. No protected wrapper run at either the implementation or verifier commit.
- No independent upstream maintenance and ownership audit for every new dependency. Build evidence and the policy findings above cover local compatibility and declared licences. The plan does not list the merger and tracer candidates requested by ADR 0009.
- I reviewed the diff by scope and read the changed checks and tests selectively. The required full human code read remains outstanding.

## Where to read code

Read `tools/delivery/src/red.rs` and `red-reporter.mjs` for the observation checks and `tools/delivery/src/dependencies.rs`, `tools/delivery/licence-evidence.json` and `quality/dependencies.yaml` for the three findings. Review `.github/workflows/delivery.yml` for the bootstrap exception, the other `quality/` files for thresholds and scan rules, and the harness, locks, role and verification code for which tests and commits count. Check Cargo, Bazel and pnpm changes for new dependencies. ADR 0009 requires a human to read the entire bootstrap change.

## Scorecard and provenance

- Clean remote clone with the unpublished implementation fetched locally and checked out detached on 2026-12-14, macOS arm64, rustc 1.100.1, Node 26.15.0, pnpm 10.33.4, Playwright 1.65.2 and Bazel 9.3.3. Merge base `a16b28666bb5dd6c811f56ce0e1c92fc832c8e59` was an ancestor of the verified commit. Local runs have no GitHub run ID.
- `cargo test --locked --offline -p aperture-cli -p aperture-delivery --features development` passed 235 tests. Bazel with `--config=ci --config=lint` passed all five test targets under `//apps/cli/...`, `//tools/delivery/...` and `//tests/acceptance/...`. Cargo fmt, Clippy, TypeScript, acceptance Prettier and ESLint passed.
- The verifier used the five Bazel JUnit files, Playwright JUnit, Clippy SARIF and ESLint SARIF 2.1.0 produced with the temporary Microsoft ESLint formatter 3.1.0. `dev verify spec 001 --json` exited 1. Structure, integrity, anti-cheat (zero hits and no new suppressions found) and unit passed. Scenario trace failed with seven missing tests. Acceptance reported 33 of 40. RED was waived by ADR 0009 and mutation was out of scope. Static analysis reported the same three errors as the standalone dependency check. Role separation on the incoming commit reported the previous stale verdict naming `d9a6461`, which this report supersedes.
- Spec supplied on main. Bootstrap tests and implementation share the implementer role under ADR 0009. Implementation trailers identify Cursor with Claude Opus 5.5 and OpenCode with Gemini 4 Neon. This independent verifier used Codex with GPT-6, session `01a27547-e668-7ec3-8032-651f1cb0c8d6`.
