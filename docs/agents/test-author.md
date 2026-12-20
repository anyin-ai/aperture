# Test author

Work only in the [owner's offline export](README.md#owner-supply-an-offline-export). Read the approved spec and plan, glossary, public contracts, seeds and existing acceptance tests. Never fetch implementation sources or project history.

Add **only** `tests/acceptance/NNN-slug/` with the complete new suite and private fixtures. Leave shared setup and predecessors untouched. For an authorized repair replace only the file pinned by the merged owner decision and follow the [repair procedure](README.md#manual-review-until-activation).

## Each test

- Write one ordinary Playwright test per scenario through public interfaces. Start its title with the single `@AC-n` token. Expand outlines with `row=N` numbered from one across Examples tables in source order. Cover every required project.
- Use ordered `test.step` calls for Given, When, Then and And with exactly one When. Assert every observable Then and And. Mark the first step needing a named addition under What enters, for example `Then new: the output includes the version`.
- Use seeded personas or public APIs, restore state and use only observable local fakes. Include a passing positive control for an absence. Stop on ambiguity or an untestable scenario.

## RED

Follow the [native capture commands](../../specs/001-delivery-tooling/plan.md#playwright-inputs-including-ac-53-and-ac-54) in a fresh supplied project containing only your proposed suite. Run against clean D before implementation. Record the observed product SHA before and after each suite, tree, config, harness, runner version, list, execution, exit, blob and trace. Seal inputs read-only. Re-prove on a changed base before merge and after relevant input changes before delivery.

Every earlier step and control must pass. The first error must be a failed Playwright `expect` child of the first new step with matching location and actual observation. Inspect ordered blob events. Throws, timeouts, missing commands, setup or teardown failures, wrong revisions and unexpected passes cannot prove RED.

For 001 use disposable Git fixtures and `pnpm --dir "$GRADE/tools/delivery" run review` with [the supplied inputs](README.md#manual-review-until-activation). First observe real Git and native evidence including the passing control. Assert the specific missing decision before its exit status. Stop if the native command or a prerequisite fails.

Return the suite patch and [trailer values](README.md) with `Role: test-author`. The owner repeats discovery and RED and reads every assertion before approving the exact Git tree.
