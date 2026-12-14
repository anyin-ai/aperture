# Verification of Spec 001

Last implementer commit verified: `64b46aec2b774253583889ac2050019f103f9069`

## Outcome

**FAIL.** Developers can scaffold, validate and lock the supplied examples, prepare role directories and render scorecards and review packets. All 33 locked examples passed four runs each. RED proof rejected unrelated fixture assertions. Some aliases with variable arguments still fail the static check. The merged amendment adds seven scenarios with no tests, no verifier wrapper and no protected report manifest. The scorecard and the standalone dependency check now agree on three licence errors.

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

A chain of two constants leading to `output.stdout` also locked. Aliasing a fixture, destructuring its status, or shadowing the output name with the fixture before assigning an alias all produced `FAILS TOO EARLY` and left no lock. These are checks on specific expressions. General JavaScript data flow and arbitrary application behavior remain outside this evidence. No new held-out tests are included with this failing verdict. The previous verifier commit fixed how the two existing scripts resolve the binary path.

For a two-row Scenario Outline, I used one parameterized test with row numbers in its titles. Both orders (1, 2) and (2, 1) wrote the lock. A single row (1), a duplicate (1, 1) and an undeclared row (1, 3) each exited 1 with the missing, duplicate or unknown row identified and no lock written.

For that same outline, both `row 1:Alice` and `row 1:` followed by a space counted as row 1. `row 1.5`, `row 1:2` and `row 1-2` were each reported as unknown, with no lock. For titles with the row at the end in parentheses, `(row 1)` and `(row 1:Ada)` worked. `(row 1:2)` and `(row 1) (row 2)` failed and left no lock. An empty Examples table failed with “Scenario Outline @AC-1 has no Examples rows”. Aliasing `output.status.toString(10)` or `output.status.toString(16)` produced RED. A variable radix in the aliased expression gave “FAILS TOO EARLY”. A direct assertion on `output.status.toString(radix)` still produced RED.

I stored the result of `output.stdout.slice(0,2)` or `output.stdout.slice(1)` in a constant and asserted on it inside Then. Both tests locked, as did `slice(-2)` and `slice(+1)`. A second slice that discarded the entire first slice failed with “FAILS TOO EARLY”, both in a chain and with a separate intermediate variable. The empty slice `slice(1,1)` and `slice(start)` with `const start=1` both produced “FAILS TOO EARLY” and left no lock.

### Concurrent lock writers and proof reuse

I started five concurrent `aperture dev spec lock red` processes in a disposable `007-red` checkout. One wrote the lock. Four exited 1 with “already running” and identified the spec. A subsequent writer exited 0 and left the lock byte-identical. I observed the same results in a second checkout that also included `013-approved-only`.

I committed the locks and used the second fixture’s lock commit as the base for `aperture dev _ci-red-select --base <sha>` on separate fixture branches. The selector required fresh proof for `007-red` after individual changes to `AGENTS.md`, `docs/adr/probe.md`, `quality/probe.yaml` and another spec’s `specs/013-approved-only/plan.md`. It reused proof on unchanged inputs and after changing only `docs-extra/probe.md`, `quality-extra/foo.md` or `specs-archive/007-red/notes.md`. The approved-only fixture needed no proof. See `tools/delivery/src/red.rs:1161–1198,2194–2258`. These checks cover writers in the same local checkout and selection against committed inputs.

I then truncated the local JSON lock to `{` on a fixture branch with an intact lock at the trusted base. `--check` exited 1 without altering it. The writer ran fresh RED proof, restored the exact original bytes and passed a subsequent check. A valid lock with a shifted base was refused. After committing a change to the spec’s notes, a fresh check again proved the test RED on the original pre-feature base. Both a `for` loop and a `for…of` loop shadowing the command result with a fixture value were rejected as “FAILS TOO EARLY”.

A local fake Docker executable logged a project-label filter for every query. I made every `docker ps` call exit 1. With only a network or only a volume present it received `compose -p aperture-red-… down --volumes --remove-orphans` for the same generated project. With no resources it received no teardown command. When a separate fake stalled for 45 seconds on every `ps`, the two probes together took about 11 seconds. The command exited 1 with “timed out inspecting Docker resources” and wrote no lock.

I also ran RED in a disposable checkout with a separate tooling directory and a different comment in the checkout’s review policy. An unchanged control wrote a lock. I then changed one of two distinct fixture files during Given, once for `docs/example/note.md` and once for `docs/example\note.md` (a literal backslash in the filename). Both runs reported the exact changed path as a visible input and refused to write the lock.

### Dependency policy failure (IMPL)

The previous implementation `fc03c48` reported 101 static-analysis errors in the scorecard and three in the standalone dependency check. This revision resolves that discrepancy on macOS. Its detached snapshot links both the root and acceptance installations (`tools/delivery/src/verify.rs:423–474`). Both SARIF producers emitted zero findings. In a separate controlled archive, linking only the acceptance test installation reproduced 101 errors. Adding the workspace installation reduced that to three. The 98 extra “declares no SPDX licence” findings came from missing local metadata.

`aperture dev verify dependencies` exited 1 with three errors and zero warnings. The versions are already in the merge base. The new check makes the existing entries visible.

- `@img/sharp-wasm32@0.35.6` lacks the required dynamic-linking evidence.
- `caniuse-lite@1.0.30001829` lacks the required data-only evidence.
- `org.checkerframework:dataflow-nullaway:4.3.1` declares `GPL-2.0-only WITH Classpath-exception-2.0`, absent from the allow-list.

### Adoption of direct dependencies

All nine new external pins meet ADR 0000 as of 2026-12-14. The release column links to the registry’s version and licence record. Each release is later than 2025-12-14 and each linked commit is later than 2026-06-14. Owner links identify the backing organisation or multiple registry owners. MIT and Apache-2.0 are allowed under ADR 0008 and `quality/dependencies.yaml`.

| Pin | Released | Commit | Owners | SPDX licence | Use in delivery checks |
|---|---|---|---|---|---|
| `glob 0.3.4` | [2026-07-21](https://crates.io/crates/glob/0.3.4) | [2026-10-08](https://github.com/rust-lang/glob/commit/057cef2824f5a96f738e52d7d8ca3e024381bcc6) | [Rust](https://github.com/rust-lang/glob) | MIT OR Apache-2.0 | Match paths and banned package names |
| `pulldown-cmark 0.13.6` | [2026-10-30](https://crates.io/crates/pulldown-cmark/0.13.6) | [2026-11-30](https://github.com/pulldown-cmark/pulldown-cmark/commit/a9dc6d93641238c5256e6e7a6a6ed072483c6e5e) | [raphlinus, Martin1887, marcusklaas](https://crates.io/api/v1/crates/pulldown-cmark/owners) | MIT | Parse Markdown sections |
| `quick-xml 0.42.0` | [2026-08-22](https://crates.io/crates/quick-xml/0.42.0) | [2026-12-13](https://github.com/tafia/quick-xml/commit/2361d401be9cabb19d2067053eadf52e4ee0ac4f) | [tafia, Mingun, dralley](https://crates.io/api/v1/crates/quick-xml/owners) | MIT | Read JUnit XML |
| `regex 1.13.2` | [2026-11-18](https://crates.io/crates/regex/1.13.2) | [2026-11-18](https://github.com/rust-lang/regex/commit/fde4946d4a3cb367338a21493ec91ec7106a12b4) | [Rust](https://github.com/rust-lang/regex) | MIT OR Apache-2.0 | Match RED diagnostics |
| `sha2 0.11.3` | [2026-11-30](https://crates.io/crates/sha2/0.11.3) | [2026-12-07](https://github.com/RustCrypto/hashes/commit/28aaa3f36a72b8967db9ace22d102b8180dd7379) | [RustCrypto](https://crates.io/api/v1/crates/sha2/owners) | MIT OR Apache-2.0 | Hash locked files |
| `spdx 0.13.7` | [2026-11-27](https://crates.io/crates/spdx/0.13.7) | [2026-12-07](https://github.com/EmbarkStudios/spdx/commit/40df589f5cab505d1efa4fd07649ce283fdbc8e6) | [Embark Studios](https://crates.io/api/v1/crates/spdx/owners) | Apache-2.0 | Evaluate licence expressions |
| `yaml-rust2 0.11.1` | [2026-08-18](https://crates.io/crates/yaml-rust2/0.11.1) | [2026-11-21](https://github.com/Ethiraric/yaml-rust2/commit/7085bdd1b2d1ccf40278e0a334a26e129754ecd6) | [davvid, Ethiraric](https://crates.io/api/v1/crates/yaml-rust2/owners) | MIT OR Apache-2.0 | Read YAML policy |
| `@cucumber/gherkin 43.1.0` | [2026-12-01](https://www.npmjs.com/package/@cucumber/gherkin/v/43.1.0) | [2026-12-01](https://github.com/cucumber/gherkin/commit/26347ace90ba6303e313779cbaaf813dd3df043a) | [Cucumber](https://github.com/cucumber/gherkin) | MIT | Parse Gherkin scenarios |
| `@cucumber/messages 35.0.0` | [2026-11-12](https://www.npmjs.com/package/@cucumber/messages/v/35.0.0) | [2026-11-12](https://github.com/cucumber/messages/commit/e0ed539970ee5a10aa3535ac1c13b00e68264712) | [Cucumber](https://github.com/cucumber/messages) | MIT | Generate Gherkin node IDs |

I exercised each use through noninteractive CLI commands and ordinary tests as a coding agent. Cargo and Bazel compiled the seven Rust crates into the development CLI. Bazel built both Cucumber targets. I ran `tools/delivery/src/scenarios.mjs` with those packages under Node and observed a parsed scenario. The CLI also exercised both packages from pnpm’s frozen installation. No step definitions or interactive setup were needed.

## Evidence per scenario

The first table covers the original 33 examples. The amendment follows separately. The local Playwright JUnit report recorded 33 tests, zero failures, zero errors and zero skips in 27.36 seconds. Each row corresponds to one matching test title under `tests/acceptance/001-delivery-tooling/`. Three additional runs produced `99 passed` with retries disabled.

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

Starting from fixture `005-untested`, six simultaneous `dev spec new` commands with different slugs produced complete spec and plan pairs numbered 006 through 011. Six simultaneous requests for `one-name` then produced one 012 directory, one success and five refusals.

Additional held-out checks rejected a missing persona, two personas, duplicate AC identifiers and zero When steps. Tier 2 fixture reports passed at 0/9, 9/10 and 17/20 mutants detected and failed at 8/10 and 16/20. Both existing verifier scripts previously failed with `./target/debug/aperture` after entering a fixture. After resolving the override against the caller's working directory, both passed with relative and absolute overrides from the repository root, a relative override from `target/` and the default Bazel binary. ShellCheck and `bash -n` passed.

Six concurrent test-author exports to distinct directories all succeeded. Of six concurrent exports to the same directory, one succeeded and five reported that the directory already existed. All seven exports retained their metadata and original spec and excluded apps and services. A clean fixture passed branch verification. An unstaged edit and the same staged edit both exited 1 naming the changed spec.

### Accepted fixture and AC-18 repairs

I compared the lock with `e9dbf21` and independently hashed all 100 listed files, including 33 tests. Every digest matched. Only the support hash for `checkout.ts` and the AC-18 test hash changed. Both paths have accepted records in `disputes.md`.

I ran the unmodified AC-18 test against a stand-in CLI that wrote a ten-entry scorecard. The control passed. Omitting either the metric or threshold and replacing either with spaces and a tab gave four failures at the corresponding assertions on lines 57 and 58. The real CLI passed this test in all four runs.

I set a private temporary directory and created an unrelated `aperture-001-control` directory. Only that directory remained under the prefix after the 33-test run, the 99 repeats and each isolated AC-18 control run. A standalone Node import registered no additional exit listener. A missing fixture raised `ENOENT` without leaving a new directory. A successful standalone checkout remained available after Node exited.

### Report details and retirement records

I supplied JUnit with one declared failure and only an error element, then the converse. Both exited 1 naming the missing kind. With identical rule IDs in the SARIF driver and a selected extension, lookup by either `ruleId` or `ruleIndex` chose the extension’s error level over the driver’s warning. Each run reported one error and zero warnings.

I used `checkout(["001-good", "011-superseder"])` with three independent changes to the superseding lock. I deleted it, set `retires[0].sha256` to 64 zeros, or replaced the new test digest with 64 zeros. In each case `dev verify spec good --json` credited 0 of 1 replacements and reported a failed acceptance entry. The intact control credited 1 of 1. This fixes the earlier invalid-hash discrepancy in `d0808b6`.

I extended the fixture with a third delivered spec that retired the superseder's replacement. `dev spec check superseder` accepted a nested `.spec.ts` file even with an unrelated invalid UTF-8 test file alongside the nested directory. Using `helper.ts` or putting the terminal replacement under `fixtures/` failed with “missing an active locked acceptance test”. Retiring a second, identically hashed copy at a different path produced a duplicate scenario finding and a missing retirement record for the original path.

Duplicating the final retirement record produced “retires it more than once”. Using a symlink for the final test or its parent directory prevented the scoped check from crediting it, as did a literal backslash in the filename.

An accepted dispute and a current replacement lock have different effects. I appended a blank line to the replacement test in the superseder fixture. An accepted dispute naming that file let `dev spec check superseder` pass. Pending approval, approval for another file and changing the scenario tag each failed. An unrelated approved-only spec still passed in all cases.

With the old digest, Playwright’s required project listed all three tests, including the original. The acceptance entry for `dev verify spec good --json` credited 0 of 1 replacements and reported “011-superseder supersedes good @AC-1 without a matching retirement record in specs/011-superseder/acceptance.lock”. In a separate fixture I set the replacement digest to match the repaired file. Playwright listed two tests, excluding the original, and the scorecard credited 1 of 1. I used `--list --reporter=list` to preserve the fixture’s XML. This comparison models the digest change and does not establish a fresh RED proof.

With malformed acceptance XML, unit XML, SARIF and mutation JSON together on a changed domain file, all four affected entries failed and routed to IMPL. The JSON written to disk matched stdout and retained all ten checks. A skipped test still failed anti-cheat with its exact path and line even after the fixture set `*.ts -diff`. With a banned dependency, the live ban and the SARIF parse error were both visible. On the implementation checkout an isolated malformed SARIF file also preserved all three actual licence errors alongside its parse diagnostic. Supplying malformed mutation JSON on a branch with no domain changes also returned a failing mutation entry.

In separate copies of the approved-only fixture I supplied one malformed report at a time. Every scorecard had ten entries and matched the JSON saved to disk.

| Supplied report | Exit | Observation |
|---|---|---|
| None | 0 | All four report checks skipped |
| Acceptance JUnit | 1 | Acceptance failed with `broken.xml`, routed to IMPL |
| Unit JUnit | 1 | Unit failed with `broken.xml`, routed to IMPL |
| SARIF | 1 | Static analysis failed with `broken.sarif`, routed to IMPL |
| Mutation JSON only | 1 | Mutation failed with `broken.json`, routed to IMPL |

### Rust suppression checks

I compared each fixture's changed commit against its base using `dev verify branch --base`. Each comparison added the same conditional `allow(dead_code)` on line 2 inside an existing multiline string and on line 4 as an attribute on a function. With both ordinary and raw Rust strings, only line 4 triggered `suppression-without-reason`. Each run exited 1 with one hit. For a multiline `cfg_attr`, both adding the unreasoned attribute and changing only its inner lint name produced a single finding on line 3. Including a reason passed with zero hits.

### Report evidence amendment

**The plan requires implementation to stop here.** The checkout supplies neither a verifier wrapper nor a manifest protected from the producer. No `report_set` field exists in `tools/delivery/src/verify.rs:255–264`. The report adapters read loose files, and the same local account controls the test outputs. I could replace the JUnit file and add a nested SARIF report after execution. No protected active record was available to invalidate, authenticate or compare. Separate temporary directories and content hashes alone cannot establish control over who can replace a record.

I exercised all four native producers. Real Playwright and Bazel JUnit and both linters' SARIF went into this checkout's ignored report directories. One additional cargo-mutants run against a pinned diff caught the `outline_row_id` mutant at `tools/delivery/src/scenarios.rs:27:5`. The native JSON records `outcomes` with `Success` and `CaughtMutant`. The adapter requires `schemaVersion` and `files` (`tools/delivery/src/reports.rs:975–979,1041–1058`). I found no trusted converter or producer verification for the intermediate input. A separate negative check copied the raw outcomes into a disposable mutation fixture. Verification exited 1 with “missing field `schemaVersion`”. The implementation checkout kept the raw result outside the adapter directories. No active run, converted mutation report or verifier evidence manifest was fabricated.

**Seven scenarios fail.** The trace reports no matching tests for all seven (TEST). The missing implementation and observed behavior below route to IMPL. The observations use isolated copies of the existing `good` fixture and are negative checks. Its own `lock.base` is the literal `fixture`, so its overall RED entry independently failed. I could not establish the passing wrapper preconditions or exercise every outline row. The individual report metrics below are still observable.

| Example | Verdict | Expected observation and evidence |
|---|---|---|
| AC-41 | FAIL | No wrapper to start a fresh run, preserve unrelated files and publish the producer manifest. No run ID was generated. |
| AC-42 | FAIL | Explicit `--reports` produced ten checks but no `report_set`, run ID, file list or digests. |
| AC-43 | FAIL | After advancing fixture HEAD with a README commit, verification credited the earlier unit XML as 3/3 passed under the new SHA. No producer SHA or stale-run diagnosis appeared. |
| AC-44 | FAIL | Replacing a passing XML file with different passing XML retained 3/3. An extra nested SARIF file increased warnings from one to two. Neither a digest mismatch nor an unexpected-file error was reported. Malformed inputs now fail even on approved specs and outside mutation scope. Anti-cheat ran independently. |
| AC-45 | FAIL | At the same SHA, changing one unit result to a failure made packet mode and the saved card show 2/3 immediately, replacing the cached 3/3. An explicit unbound copy still rendered a packet without the required binding diagnostic. The fixture’s overall status was already fail. |
| AC-46 | FAIL | Local packet mode returned 1 and rendered eight headings with the RED waiver, but could not identify a fresh producer run for the verifier commit. |
| AC-47 | FAIL | No wrapper or controlled active record to invalidate on interruption. A first successful bound run was unavailable, so interruption rows could not execute. |

The branch check rejected unstaged and staged edits. A separate spec verification also rejected a staged change after I restored the working copy's bytes to HEAD. I committed four reports under `fixtures/fresh's files`, outside the fixture's ignore rules, and passed that relative directory with `--reports`. The generated acceptance rerun quoted the directory and base. With the workspace dependencies linked and pnpm’s pre-run install check disabled, the rerun passed both greeting tests. It created fresh acceptance XML and a link to the original unit directory under a separate temporary directory. The original XML was unchanged, no rerun directory appeared under the tracked reports and Git status remained clean. The only failing entry was the fixture’s RED proof, so the rerun exited 1.

## Try it

Run from a fresh clone at the verified commit with both Git objects available. These commands reproduce local diagnostics only. They do not establish AC-41–47 provenance. Use the tools in section 8 with Cargo, Clippy, npm, Git and local loopback access. The delivery tests and the CLI development packet test use Node with native TypeScript support. As documented in `apps/cli/AGENTS.md`, put that Node version on PATH and install the acceptance dependencies before running either Cargo suite. I used Node 26.15.0 and pnpm 10.33.4. Use the online commands below to populate Cargo’s cache from the workspace lockfile and install both pinned producers under a fresh temporary directory. My local cache already held those dependencies, so I also passed `--offline` to Cargo for those steps. The Docker socket inside it stays absent. Keep the same shell for the commands below.

```sh
scratch="$(mktemp -d "$PWD/.git/verifier-tools.XXXXXX")" || exit 1
unset DOCKER_CONTEXT
export DOCKER_HOST="unix://$scratch/no-docker.sock"
export PATH="$scratch/bin:$PATH"
cargo fetch --locked
cargo install --locked --root "$scratch" --version '=0.8.0' clippy-sarif
cargo install --locked --root "$scratch" --version '=27.1.0' cargo-mutants
clippy-sarif --version
cargo mutants --version
cargo build --locked --offline -p aperture-cli --features development
export ACCEPTANCE_APERTURE="$PWD/target/debug/aperture"
pnpm install --frozen-lockfile --ignore-scripts --ignore-pnpmfile
node --input-type=module -e 'import {checkout} from "./tests/acceptance/001-delivery-tooling/checkout.ts"; console.log(typeof checkout)'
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

Reproduce the separate native mutation probe on the changed file. The diff uses the recorded merge base and verified source commit even if the remote branch moves. This single mutant has no effect on the domain and application score. The raw output stays under `target/mutation-probe/mutants.out/`.

```sh
export CARGO_NET_OFFLINE=true
git diff --no-ext-diff a16b28666bb5dd6c811f56ce0e1c92fc832c8e59 64b46aec2b774253583889ac2050019f103f9069 -- tools/delivery/src/scenarios.rs >target/scenarios.diff
cargo mutants -p aperture-delivery --in-diff target/scenarios.diff -f 'tools/delivery/src/scenarios.rs' -F 'replace outline_row_id .* with None' -o target/mutation-probe -j 1 -- --lib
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

To check the parser packages under Bazel and run the existing verifier scripts, use the commands below. Both scripts accept a caller-relative binary.

```sh
bazel build --config=ci --lockfile_mode=error //apps/cli:aperture //tests/acceptance:node_modules/@cucumber/gherkin //tests/acceptance:node_modules/@cucumber/messages
printf 'Feature: greeting\n  Scenario: say hello\n    Given a name\n    When a greeting is requested\n    Then hello is displayed\n' | node --input-type=module -e "$(cat tools/delivery/src/scenarios.mjs)" "$PWD/bazel-bin/tests/acceptance"
for script in tests/verifier/001-delivery-tooling/*-boundaries.sh
do
  bash "$script" ./target/debug/aperture
  bash "$script"
done
```

## Unrequested changes

Verifier judgment. The standalone `verify dependencies` command, sixth delivery CI check and versioned licence evidence extend the five named CI checks. The plan includes the dependency policy and the repository requires enforcement. Root `rustfmt.toml` also sets the edition globally. I found no service or contract changes.

## Changed expectations

The merged spec adds AC-41 through AC-47. The new policy files define review rules and licence checks, 70% and 85% mutation thresholds from ten mutants, and zero new flakes. The acceptance harness separates required from pending tests. Spec 001 adds a lock and records accepted bootstrap repairs in `disputes.md`. The two changed harness hashes match the files. Of the 33 locked test files, only AC-18 changed since `d0808b6`. The accepted repair now requires nonblank metric and threshold values. The separately approved checkout repair cleans up temporary fixtures. The accepted launcher dispute names the product working directory. The launcher also sets timeouts, isolates the configuration directory and removes an inherited Docker context when a host is supplied. The suite also evaluates static conditional expressions in test titles. These additional changes need maintainer review. Three subprocess probes verified that the default preserves an inherited context, an explicit host removes it and an explicit context alongside that host wins. Spec and plan match the merge base. No public API, database migration or snapshot changed.

## Not verified

- No live stack or Spec 000 suite. Spec 001 runs local fixture repositories with no service changes. Docker unavailability was simulated with a nonexistent socket.
- No repository-wide CI, remote workflow verdicts, branch protection, secret or vulnerability scans, or human approval. PR 25 explicitly uses an advisory PR-built grader because the merge base lacks this tooling.
- No converted mutation score or full changed-file mutation run. The scorecard found no changed domain or application files in scope. The native one-mutant probe is separate. No protected wrapper run at either the implementation or verifier commit.
- The plan does not list the merger and tracer candidates requested by ADR 0000.
- I reviewed the diff by scope and read the changed checks and tests selectively. The required full human code read remains outstanding.

## Where to read code

Read `tools/delivery/src/red.rs` and `red-reporter.mjs` for the observation checks and `tools/delivery/src/dependencies.rs`, `tools/delivery/licence-evidence.json` and `quality/dependencies.yaml` for the three findings. Review `.github/workflows/delivery.yml` for the bootstrap exception, the other `quality/` files for thresholds and scan rules, and the harness, locks, role and verification code for which tests and commits count. Check Cargo, Bazel and pnpm changes for new dependencies. ADR 0009 requires a human to read the entire bootstrap change.

## Scorecard and provenance

- Clean remote clone with the unpublished implementation fetched locally and checked out detached on 2026-12-14, macOS arm64, rustc 1.100.1, Node 26.15.0, pnpm 10.33.4, Playwright 1.65.2 and Bazel 9.3.3. Merge base `a16b28666bb5dd6c811f56ce0e1c92fc832c8e59` was an ancestor of the verified commit. Local runs have no GitHub run ID.
- `cargo test --locked --offline -p aperture-cli -p aperture-delivery --features development` passed 303 tests. Bazel with `--config=ci --config=lint` passed all five test targets under `//apps/cli/...`, `//tools/delivery/...` and `//tests/acceptance/...`. The two scaffold tests that failed under Bazel at `79b7e03` now passed with their own rules file. Cargo fmt, Clippy, TypeScript, acceptance Prettier and ESLint passed.
- Both verifier scripts passed ShellCheck and ran successfully with the default Bazel binary and explicit relative and absolute Cargo paths. I also ran both with relative paths from the `target` subdirectory.
- The verifier used the five Bazel JUnit files, Playwright JUnit, Clippy SARIF and ESLint SARIF 2.1.0 produced with the temporary Microsoft ESLint formatter 3.1.0. `dev verify spec 001 --json` exited 1. Structure, integrity, anti-cheat (zero hits and no new suppressions found) and unit passed. Scenario trace failed with seven missing tests. Acceptance reported 33 of 40. RED was waived by ADR 0009 and mutation was out of scope. Static analysis reported the same three errors as the standalone dependency check. Role separation on the incoming commit reported the previous stale verdict naming `d12600b`, which this report supersedes.
- Spec supplied on main. Bootstrap tests and implementation share the implementer role under ADR 0009. Implementation trailers identify Cursor with Claude Opus 5.5 and OpenCode with Gemini 4 Neon. This independent verifier used Codex with GPT-6, session `01a27547-e668-7ec3-8032-651f1cb0c8d6`.
