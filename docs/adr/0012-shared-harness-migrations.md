# 0012. Migrate the shared acceptance harness without changing test expectations

Status: accepted

## Context

Each `acceptance.lock` records the shared harness. Changing one file such as `tests/acceptance/_harness/suite.ts` can invalidate locks for both pending and delivered tests. A test author may write only one spec's lock and may not change the harness. A maintenance pull request may change neither. Updating hashes alone would give no evidence that the same assertions still catch regressions.

## Decision

This amends [ADR 0009](0009-delivery-tooling.md) on lock integrity and [ADR 0010](0010-role-separation.md) on pull request kinds. It defines a dedicated migration pull request for one shared harness change across affected specs. **This decision grants no permission or waiver.** Refuse migrations until a later Tier 2 spec delivers the protected policy and the merge-base grader enforces it.

**Authorize one change.** Before work starts, the maintainer records the trusted base commit, the exact existing regular files under `tests/acceptance/_harness/`, the intended effect and any permitted change in which cases run. The author cannot approve or verify the change. An independent Tier 2 verifier and a human code owner other than the author review the exact final revision. Any change to the revision or its inputs invalidates the approval and evidence.

**Derive the only permitted diff.** The trusted grader checks the baseline, enumerates every spec lock, including historical delivered locks, and computes SHA-256 from the immutable candidate files. Alongside the authorized harness edits, require exactly the corresponding `harness` hash substitutions in every affected lock. Preserve every other lock byte, including the original proof base, runner, version, tests, support and retirements. Reject missing or extra changes, additions, deletions, renames and symlinks. Tests, fixtures, expectations, product, policy, workflow and grader cannot change in this pull request.

**Prove the result.** In a clean clone and stack, the verifier compares baseline and candidate inventories by spec, scenario tag, file and outline row. Account for every difference against the authorization. Run the entire required regression suite without skips or retries, check pending selection and use negative controls to show failures still surface. For every affected non-exempt lock, including pending specs, reproduce RED with the candidate harness against the trusted product at that lock's recorded pre-feature commit. Preserve the original evidence. If replay is impossible or fails, stop.

**Protect the verdict.** Run candidate code in isolation, unprivileged and without secrets. Keep merge-base policy, grader, runner and evidence collector outside its write access. Bind independent results to the base and candidate commits, product, harness and lock digests, and run IDs. Reject missing, stale or solely self-reported evidence.

## Consequences

Merge or revert the harness change and all its digest substitutions together. Ordinary lock checks stay binding. Changes to expectations still require supersession or an accepted dispute under ADR 0009.

The one-time Spec 001 bootstrap authorization in [PR #25](https://github.com/anyin-ai/aperture/pull/25) covers the scoped `suite.ts` repair and its single hash in the 001 lock under ADR 0009. It neither activates this rule nor extends the bootstrap exemption.
