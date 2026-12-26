# Delivery roles

Follow [ADR 0014](../adr/0014-delivery-checks.md), [the 001 plan](../../specs/001-delivery-tooling/plan.md) and [role permissions](../../quality/roles.yaml) from current protected `main` (D). Use one PR kind and one spec per feature PR. Preserve merge history.

1. [Spec author](spec-author.md): start in a fresh worktree at D. The owner's merge approves the examples.
2. [Test author](test-author.md): work offline in an export. The owner independently checks discovery, assertions and RED on D before merging the exact tests and fixtures as pending.
3. [Implementer](implementer.md): start a separate worktree from D with that pending suite. Stop after local commits.
4. [Verifier](verifier.md): use a clean clone of the delivery branch and a clean stack. Return the verdict, held-out tests and packet for the same delivery PR. The owner reads the packet and decides whether to merge.

Start each role in a new session. Give it `AGENTS.md`, its role prompt and the spec number. Hand off files only. Each feature commit ends with exactly one nonempty value for each trailer:

```
Spec: <NNN>
Role: <spec-author|test-author|implementer|verifier>
Session: <unique session ID>
Agent: <coding agent>
Model: <model ID>
```

Check sessions against merged handoffs and current commits. Reject unknown model families. Tier 2 needs a verifier from a different family than every implementer. Maintenance changes no asserted behavior and uses only `Role: maintainer`, no `Spec`.

Only the separate `anyin-dev` publisher receives a short-lived repository-only installation token for branch and PR writes. Limit workflow write to approved publication. Agents receive no App key or owner credentials and never publish, approve, merge or change settings.

## Owner: supply an offline export

After alignment, set `D` to the full protected commit. From a clean checkout, prepare two fresh absolute directories, `EXPORT` and `GRADE`, outside any repository. Use only existing paths in the test-author read list. For 001:

```bash
set -euo pipefail
mkdir "$EXPORT" "$GRADE"
git archive "$D" AGENTS.md README.md docs specs openapi quality tests/acceptance | tar -x -C "$EXPORT"
git archive "$D" package.json pnpm-lock.yaml pnpm-workspace.yaml tsconfig.base.json \
  tests/acceptance/{package.json,tsconfig.json,playwright.config.ts} tools/delivery/package.json |
  tar -x -C "$GRADE"
pnpm --dir "$GRADE" install --ignore-scripts --frozen-lockfile --package-import-method=copy \
  --filter @aperture/acceptance --filter @aperture/delivery
```

Include `proto` and `seeds` when present. Prepare dependencies before isolation. Supply the pinned Node, pnpm and Git executables, runner and public command. Check for escaping links and exercise the command with disposable fixture history. Expose no project history, implementation sources, network, credentials, shared caches or path back to a checkout. For later features provide only reviewed public executables and local fakes as needed. Return only the new suite as a patch with session provenance.

## Manual review until activation

Export `GRADE`, `REPO` and `INPUT` as absolute paths (runner, review checkout, fresh read-only inputs), `BASE` and `HEAD_SHA` as full commit IDs. Run `pnpm --dir "$GRADE/tools/delivery" run review` with the [native inputs](../../specs/001-delivery-tooling/plan.md#review-command) and Python 3 available. The owner still reviews the evidence manually.

- Inspect the net diff and every commit, including restored edits, both sides of renames, modes, deletions and links. Require D as ancestor; allow only authenticated clean base syncs with the expected merge tree. Stop on ambiguous history. Check the actual isolation and intent behind the trailers.
- Compare discovered and executed identities both ways by spec, tag, row, project, Playwright ID and location. Use fresh separate projects containing only the selected suites. Map 000's unnamed project to `test`. Follow [005's mode schedule](../../specs/005-real-sign-in/plan.md). Missing projects, extra cases, skips, focus, expected failures, retries or incomplete runs block.
- Keep all eight 000 and 57 promoted 001 cases required. Freeze the reviewed Git paths, modes and blobs of both pending and required suites, including support files and associated scenarios. Pending results never substitute for required passes. Queue explicit `Supersedes` pairs; reject cycles and conflicting claims. Promote only on the approved passing delivery merge with `Required: NNN-slug`. Retire only named active predecessors at that merge. Discover whole suites first and use `--test-list` for mixed files.
- For a dispute, stop. A separate owner decision merged in `disputes.md` pins case, path, old blob and pre-feature SHA. Only an independent test author can replace that file once. Require fresh RED there and required passes on current D including any repaired required case. Pending stays pending. Return to spec if proof is impossible.

## Owner: bootstrap CI and merge

Require up-to-date PRs with required statuses, one approval, code-owner review, stale approval dismissal and independent approval of the last reviewable push. No ordinary bypass, including for the App. Set read-only Actions defaults and disable Actions creating or approving PRs.

After alignment lands, `@astrowq` dispatches `.github/workflows/ci.yml` on **main**, supplying the open PR number. Verify the event, actor, workflow path and revision D independently in Actions. The PR workflow cannot authorize a merge. Use `none` for ordinary checks, `red` for the 001 test PR and `delivery` for its delivery. A missing required proof blocks even when the ordinary workflow passes.

The six existing jobs test the live merge M. RED separately runs the proposed 001 directory against D; delivery runs D's pending suite against M. The proof job preserves the native exit status. Expected RED leaves a failed job for inspection; never count it as a successful producer or waive an ordinary required check. Repeat [the controls and every observation](../../specs/001-delivery-tooling/plan.md#playwright-inputs-including-ac-53-and-ac-54) independently and retain the evidence and human decision with the PR. Owner and verifier must review the first checker manually, including negative controls.

Check each expected job and step, checkout, native result, artifact ID and digest for this repository, PR, workflow, scope, run and attempt. Reject missing, stale, malformed, advisory, skipped, cancelled or failing required evidence. Rerun the whole workflow on retry. Immediately before approval and merge, repeat the live checks: current main and PR base D, head ref B, merge ref M with ordered parents D and B, workflow revision D. Any drift blocks. Dispatch success alone cannot satisfy a required status.

The 001 implementer grant expired at delivery merge. To replay the historical verifier tests, export `tests/verifier/001-delivery-tooling/` into a fresh directory outside the checkout, with the frozen `tests/acceptance/001-delivery-tooling/roles.yaml` as that export's `quality/roles.yaml`. Run the exported `review.test.mjs` with `node --test` and `GRADE` pointing to the installed runner. Keep this policy out of live reviews. Run the delivery unit tests from the checkout to check expiry against current policy.

Ordinary CI requires all 65 cases. Enforcement remains pending a separate protected maintenance PR. The owner must prove successful and refused runs from the landed base, including changed workflow, stale attempt and cancelled-job controls. Block later features until enforcement is confirmed.
