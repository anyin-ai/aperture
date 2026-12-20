# 001. Delivery tooling: plan

## What enters

Four comparisons over Git, [Gherkin](https://github.com/cucumber/gherkin), [Playwright](https://playwright.dev/docs/api/class-reporter) and [Actions](https://docs.github.com/en/actions/reference/workflows-and-actions/contexts). One repo-only package script, `review`, exposes the same decisions locally. Keep Node, pnpm and the existing acceptance project. No `aperture` command, service, screen, container, API, schema, new role or persistent evidence format. [ADR 0014](../../docs/adr/0014-delivery-checks.md) gives the alternatives and size budget.

## Order and authority

1. **Human merges the spec amendment.** Read every example and ADR change. Preserve the earlier approvals, including #41 and the identity boundaries merged in #30. No dependency on #25 or proposed policy changes such as #38. This merge authorizes the following narrow transition only. It neither activates checks nor marks 001 delivered.
2. **Separate maintainer alignment PR, reviewed and merged before tests or implementation.** Use `Role: maintainer`, no `Spec`. The owner approves the exact protected diff below under 0014. This is setup only: no 001 assertions, decisions, product changes or edits to 000 tests. Check a fresh export, native review command, pending isolation and all eight required boot cases. Stop if the base rules and documented permissions disagree.
3. **Test PR.** Fresh test-author export; return only `tests/acceptance/001-delivery-tooling/` as a patch. Owner independently repeats discovery and real RED, reads every assertion and approves those exact Git bytes. Existing required CI stays green. Merge pending before implementation.
4. **Delivery PR.** Only for this delivery the aligned base permits `Spec: 001`, `Role: implementer` to add `tools/delivery/*.mjs` (checks, reporter and unit tests) and change only `scripts.review` in that package. No workflows, policy, acceptance files, dependency changes or other protected paths. The verifier follows in a new session and writes only `specs/001-delivery-tooling/verification.md` and `tests/verifier/001-delivery-tooling/`. Run the candidate as untrusted software against the merged black-box tests. Owner and verifier independently repeat the checks by hand, including negative controls and final-tip CI. Candidate output cannot approve this PR.
5. **Activation.** After human delivery merge, the owner removes the one-use grant and wires the reviewed checker in a separate protected maintainer PR. Require all 001 cases immediately on `main`; verify both a successful run and controlled refusals from the landed base before requiring the workflow. Block later features until enforcement is confirmed. No continuing exception for grader changes.

### Alignment diff for the owner

- `AGENTS.md`, `CONTRIBUTING.md`, `README.md`, `docs/architecture.html`, `docs/agents/{README,spec-author,test-author,implementer,verifier}.md`: replace lock, CLI, bootstrap, self-publishing and scorecard instructions with these commands, permissions, gates and handoffs. Update M0b status and local-probe sequencing. Leave 000's history and 002–005's behavior intact.
- `quality/roles.yaml`: replace lock writes with add-only test submissions, scoped repairs and the 001-only grant above, expiring at its delivery merge. Protect disputes, verdicts, held-out tests, suite selection, harness, fixtures, runner/config, grader inputs and their manifests and lockfiles in addition to existing protected paths. Deny implementers all `specs/**` writes except reporting their own dispute. Reserve approval of disputes, shared runner setup, policy and CI changes to separately reviewed maintainer PRs. Record permitted paths explicitly, including the setup exceptions below. Keep the trailer and family rules. Record the unchanged tiers in `quality/thresholds.yaml`.
- `.github/CODEOWNERS`: mirror those protections, including itself, under `@astrowq`. `.github/workflows/ci.yml`: keep existing checks; run only required cases in the ordinary acceptance job and run new cases separately for proof. Preserve native output for successful and failing attempts. Provide a protected, pinned workflow entry independent of the PR for authoritative runs; never trust the PR's copy of this file. `.github/pull_request_template.md`: eight headings below.
- `tools/delivery/package.json`, `pnpm-workspace.yaml`, `pnpm-lock.yaml`: register the private package, pin adopted dependencies and provide the native command below. Only the owner may adjust shared `tests/acceptance/playwright.config.ts` for project selection and reporting. Pin the initial required suite to `000-boot` during bootstrap; explicitly select 001 for RED and delivery. Keep 000's files and support untouched. Check that the ordinary job cannot discover pending cases by accident.

**Rollout settings (owner only).** Require PRs, one approval, code-owner review for protected inputs, approval of the last reviewable push by someone other than its pusher, dismissal of stale approvals and required statuses on an up-to-date branch. No ordinary bypass, including for the App. Set Actions permissions read-only by default and disable Actions creating or approving PRs.

Only the separate `anyin-dev` publisher gets a short-lived repository-only installation token for branch and PR writes; workflow write is limited to authorized workflow publication. No agent receives the App key or owner credentials, changes settings, approves or merges. The owner makes the final decision independently of the candidate.

## Review command

Use the same invocation before and after 001. `GRADE` is the supplied runner directory; `REPO` is the checkout under review (for acceptance, a disposable Git fixture with its own local history). `BASE` and `HEAD_SHA` are full IDs. `INPUT` is a fresh read-only directory supplied by the caller. Export these absolute paths and IDs, then run:

```sh
pnpm --dir "$GRADE/tools/delivery" run review
```

In alignment this is a package alias for the existing manual inspection: `git -C "$REPO" log --format=fuller --name-status "$BASE..$HEAD_SHA"`. It must actually enumerate the fixture commits and paths. No dummy grader, canned exit or conditional fallback. 001 extends that review with the four decisions below. Print the relevant case, commit or producer, observation and reason to stdout; exit 0 for an accepted review, 1 for a policy refusal. Invocation, setup and unreadable repository errors are distinct (exit 2). A local review never publishes a CI result.

### Playwright inputs (including AC-53 and AC-54)

The protected caller prepares a fresh runner directory per suite with only its selected test folders. `required/` gets D's active suite (omit predecessors only on their replacement delivery), `red/` only the proposed or repaired tests, `replacement/` only the delivering spec's pending tests. Keep unrelated pending folders out. Discover the whole selected tree before filtering retired cases; use Playwright `--test-list` for exact active cases in mixed files. Check exclusions against reviewed pairs. Use the same selection and projects for list and run.

With `S` the fresh absolute suite directory under `INPUT`, run from the prepared acceptance project (`"$@"` holds those selectors):

```sh
pnpm exec playwright test "$@" --list --reporter=json > "$S/list.json"
PLAYWRIGHT_JSON_OUTPUT_FILE="$S/results.json" PLAYWRIGHT_BLOB_OUTPUT_DIR="$S/blob" \
  pnpm exec playwright test "$@" --retries=0 --forbid-only --reporter=json,blob --trace=on
```

Capture the execution status in `exit.txt` even on failure. Seal inputs read-only before review. The protected launcher checks `git rev-parse HEAD` of the clean product checkout before and after each suite. For RED pass that observed commit as `PRODUCT_SHA` to `review` (local fixture checkout for AC-53/54, protected `needs.red.outputs.product_sha` in CI). Compare with independent `BASE` or the owner-pinned pre-feature SHA for a repair.

**Before the test PR**, the owner demonstrates passing, failed `expect` and plain throw controls on the pinned standalone runner. Inspect the [native blob](https://playwright.dev/docs/test-reporters#blob-reporter) events manually (`unzip -p "$S"/blob/*.zip report.jsonl`) and replay with `pnpm exec playwright merge-reports --reporter=html "$S/blob"`. Confirm ordered steps, parentage, location and an errored `expect` child only for the assertion failure. Later replay through the [reporter API](https://playwright.dev/docs/api/class-teststep) with `--reporter="$GRADE/tools/delivery/reporter.mjs"`. JSON alone may omit assertions. If capture, selection or the distinction fails, stop before the test PR; no source or stack-text inference.

**001's own RED.** Run the commands above with only `001-delivery-tooling/` against the aligned runner. In each outer test confirm that Git shows the intended diff, discovery works, the passing control runs and the inner case or native output exhibits the intended condition. Mutate one input at a time for impossible or incomplete runs. In the first new step assert the specific review decision about those observations, then the exit status. For example, Git shows X changing the fixture even after restoration; the assertion expects the refusal naming X, role and path. The native review completes but gives no refusal. A missing review command, empty history, failed control, unmatched filter, fabricated failure or arbitrary output mismatch proves nothing. Repeat against the candidate with identical inputs. If the owner cannot establish a meaningful failing observation for a row, stop and amend the example before proceeding.

### CI inputs (AC-58 through AC-60)

- **Expected:** the protected caller supplies the current [PR response](https://docs.github.com/en/rest/pulls/pulls) as `INPUT/pr.json` (repository, number, D=`BASE`, B=`HEAD_SHA`), `MERGE_SHA` from `refs/pull/<number>/merge` with ordered parents D and B, `GITHUB_RUN_ID` and `GITHUB_RUN_ATTEMPT`. Pin W to `.github/workflows/ci.yml` at D; check `GITHUB_WORKFLOW_REF` and `GITHUB_WORKFLOW_SHA` against that pin. The protected workflow at D sets `REQUIRED_PRODUCERS` by scope before execution (`acceptance,unit` in the fixture). Never derive requirements from returned jobs.
- **Observed:** under `INPUT`, supply `run.json`, `jobs.json` and `artifacts.json` as native [run](https://docs.github.com/en/rest/actions/workflow-runs), [attempt jobs](https://docs.github.com/en/rest/actions/workflow-jobs) and [artifact](https://docs.github.com/en/rest/actions/artifacts) responses, `needs.json` as the Actions `needs` context and `artifacts/<id>.zip` as downloaded. Each protected `needs.<job>.outputs` exposes `base`, `head`, `merge`, `workflow` (path at revision), `run`, `attempt`, `producer`, `product_sha`, `artifact_id` and `digest`. Fixtures vary these observations independently of expectations. No PR-provided authority.

## Four checks

### 1. Scenario trace

Parse one fenced `gherkin` block per scenario under Scenarios as a generated Feature. Require a unique numeric spec folder, one canonical `@AC-n`, one glossary persona, legal mode and seed tags, exactly one When and a Then. Expand Examples in source order. The owner checks domain words, observable Then lines and their assertions.

Match the exact spec directory, single leading title token `@AC-n`, `row=N` for outlines (one-based across tables, plain case row 1), and actual Playwright project. One logical test per scenario, one discovered and executed instance per expected row and mode. Use `test` until `ory` exists; map 000's unnamed default to `test`. Honor explicit mode tags and [005's schedule](../005-real-sign-in/plan.md) for both projects. A required unavailable mode blocks. Fixture projects exercise both now.

Compare expected, discovered and executed identities in both directions, including Playwright ID and location between list and run. Reject missing, duplicate, orphan, extra tag, wrong project, focus, skip/fixme, expected failure, retries or incomplete runs. Require exactly one actual pass per required case. Apply the same cardinality to RED with the failure rule below. Separate flake runs have distinct evidence.

### 2. Role and path integrity

Read policy, roles, paths, model families, test config and baselines from current protected base D. Require D as ancestor of the PR head. Inspect every PR commit and the net tree, including deletions, both sides of renames, file modes and reverted edits. Reject links escaping a tree and unreviewed merge changes. Allow a clean base sync only from authenticated base history; check the resulting tree against Git's clean merge. Reject ambiguous history.

Classify by paths and trailers, never branch name. One kind and one spec per feature PR; only delivery combines implementer and verifier. Require exactly one nonempty `Spec`, `Role`, `Session`, `Agent`, `Model` trailer per feature commit. Compare sessions across merged handoffs and current commits. Reject shared sessions across roles, unknown families and Tier 2 family overlap with any implementer. Maintenance requires `Role: maintainer`, no spec or change to asserted behavior. The owner checks intent and actual isolation.

- **Approved:** only the reviewed spec exists. **Pending:** the test PR adds the complete traced suite and its private fixtures under its own folder. The merged Git tree freezes them and the associated scenarios. Compare paths, modes and blobs against D; forbid changes to pending and required tests alike, including support files. Discover pending tests separately; their product result never counts towards the required suite.
- **Required:** start with the eight reviewed 000 cases. A delivery must start with a pending suite on D and pass every new case plus required regressions. Use the reviewed delivery merge with explicit `Required: NNN-slug` in the verifier verdict, all cases passing and the owner's approval. Verify the transition against D; a file appearing on a branch confers no status. Preserve merge history and freeze both pending and required trees. No test selection from PR configuration.
- **Supersession:** only explicit predecessor → replacement pairs under `Supersedes` count. Queue 002's references to 000 and 004's to 003 even before predecessor delivery. Validate IDs, reject cycles, competing claims and old-file edits. At delivery require active predecessors on D and passes for every replacement and unaffected required case. Only that merge promotes the set and retires the named predecessors. Exclude retired cases from selection; never mark them skipped.
- **Repair:** implementer records a dispute and stops. A separate owner decision merged in `disputes.md` pins case, path, old blob and pre-feature SHA. Only the independent test author may replace that file in a repair PR. Re-discover all cases, independently re-prove the new bytes RED on that revision and rerun required regressions on current D including the repaired required case. Bind consent to the old blob so it expires on use. A pending case stays pending. If a valid RED cannot be reproduced, return to the spec.

### 3. RED proof

For every new row and mode run just the proposed tests with the trusted runner against clean D before implementation. Overlay only the reviewed proposed test directory, including its private fixtures, outside the product tree. Record the product SHA, test tree, harness, config, runner version and native run. Re-prove on a changed base before test merge and after relevant input changes before delivery. A later incidental pass is no proof. Preserve the original pre-feature revision for repairs.

Use ordered `test.step` observations for Given, When, Then and And. Mark the first step needing a named addition under What enters with `new:` after the keyword. All prior steps and positive controls must pass. Require the first error to be a failed Playwright `expect` inside that step with matching location and actual observation. Reject earlier failures, throws, timeouts, missing binaries, setup or teardown errors, unexpected passes and wrong revisions. The owner reads the trace and test to decide whether the first dependency, assertion and reason are genuine. A label cannot establish that. During bootstrap inspect each trace by hand against this same rule; retain the run and review record with the test PR.

### 4. Verification freshness

Require a distinct verifier commit and `Verified: <full SHA>` in `verification.md` with a passing verdict and evidence per case. A is the last change outside the verifier's own verdict and held-out paths, whoever made it. Every base update counts, including merges. Reverify after fixes, rebases or syncs. A newer verifier-only commit B preserves A but always requires fresh CI. Require the latest base D, head B and current tested merge M with parents D and B. Recheck all three at merge; any drift blocks.

Run protected producers from D in clean, isolated jobs with fixed tools, scope and empty outputs. Test M; RED tests the recorded pre-feature tree separately. Execute PR code only without secrets or write authority, isolated from grading and publication. A trusted final job runs even on failures and consumes data only. Bind each required job and output to repository, PR, B, D, M, workflow path and revision, run, attempt, producer identity and scope. Check current job and step conclusions, actual tested checkout, immutable artifact ID and digest, and native result against expected scope. Use the protected upload step's ID and digest outputs for this attempt; never select by filename or trust metadata in the archive. No shared output directories, result reuse, PR-supplied manifests or prior attempts. Rerun the whole workflow on retry.

Require exact current producer coverage. Reject skipped, cancelled, neutral, advisory, failed or missing jobs, unexpected or missing output, changed bytes, malformed or failing reports. A file, job name or aggregate green badge alone earns no credit. For RED the producer must successfully validate the expected failure. Keep native Playwright, Bazel/JUnit, lint and mutation results with their producing jobs. Each protected producer validates its own native results and threshold; the final job checks identity and completion without rebuilding report adapters. Pin applicability in base policy before execution; report inapplicable checks explicitly. Never infer a pass from absence.

## Independent review

Use [Git archive](https://git-scm.com/docs/git-archive) at D for the test author's allowed paths only (`quality/roles.yaml` read list, existing paths only). Supply a standalone runner with pinned Playwright, dependencies, config and the public `GRADE` command. Check it works offline with only disposable fixture history. No links back, implementation source, project history, credentials or network. Use separate worktrees for spec and implementation, a fresh clone and clean stack for verification. Files only between sessions. Third parties use observable local fakes only.

The verifier reruns native CI, held-out tests and independent flake runs, reads every diff for weakened assertions, special cases and suppressions, and checks dependency evidence. Zero new flakes. Changed domain/application lines: 70% mutation Tier 1, 85% Tier 2 from ten mutants; below ten list survivors for judgment. Report coverage only. One verifier per delivery. Human reads all Tier 2, protected changes, new dependencies and boundaries, and one in five Tier 1 by PR-number hash. Tier 0 keeps ordinary checks and owner outcome review.

Write the packet in order: **Outcome; Evidence per scenario** (Then and evidence, UI before/after); **Try it; Unrequested changes** (judgment); **Changed expectations; Not verified** (explicit “none” only when complete); **Where to read code; Scorecard and provenance** (A, B, D, M, environment, role sessions and models, run/attempt links, status, metric, threshold, rerun and SPEC/TEST/IMPL route). Update the PR text after final CI without another commit.

## Verify before implementation

- Check parser and dependency maintenance, backing, licence and Bazel fit against current ADRs 0000 and 0008. If the JS parser fails, evaluate the [Rust parser](https://github.com/cucumber-rs/gherkin); require a new decision before any exception.
- Confirm stable discovery IDs with skipped and retried controls. Prove workflow origin, producer isolation and binding with changed workflow, stale attempt and cancelled-job controls.
- **Fallback if required workflows are unavailable:** hold merge for an owner dispatch at D. `GITHUB_SHA` is D; dispatch supplies no PR event. From the PR number fetch the live PR, current `main`, head and merge refs. Check D, B, M and both parents as above, verify the protected workflow path and revision at D, then explicitly check out and test M. Repeat those checks immediately before human approval and merge. Stop on missing evidence or drift; a dispatch success alone cannot satisfy a required status.
