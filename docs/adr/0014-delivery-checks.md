# 0014. Four delivery checks over Git and native CI evidence

Status: proposed. Takes effect on human merge of the [001 amendment](../../specs/001-delivery-tooling/spec.md). Supersedes the machinery in 0003, 0004, 0009 and 0010 and the assumed 001 CLI surface in 0011. Until then the accepted decisions stand.

## Context

Boot shipped with Git, Bazel and Playwright. Spec 001 has approved scenarios, including the report amendment, but no delivery. Maintaining a second CLI, locks and a local report store would give one maintainer two ways to decide which code and tests ran. The dangerous errors are omitting a case, changing the grader, accepting the wrong failure and reusing a verdict.

## Decision

Keep the four independent sessions and three feature PRs. Use reviewed Git trees for pending and required tests, native runner reports for observations and protected CI for run identity. Add just four comparisons: scenario trace, role and path integrity, RED proof and verification freshness. Their [contract and rollout](../../specs/001-delivery-tooling/plan.md) are part of this decision. Aim for 300–500 lines of custom executable glue across all four checks, including reporter code and scripts embedded in workflows. Exclude tests and declarative CI configuration. If the boundary grows, return to the owner with a measured breakdown before expanding it. Never trade a gate for the line target.

The owner reviews the scenarios, the meaning of assertions and RED, session isolation, possible special cases and the verifier's packet. A green check proves none of those judgments. Keep existing risk thresholds, human reads, native scans and the rule that unverified work is disclosed. No source heuristics for test intent.

## Candidates and limits (ADR 0000)

- [Git archive](https://git-scm.com/docs/git-archive), [diff-tree](https://git-scm.com/docs/git-diff-tree) and [interpret-trailers](https://git-scm.com/docs/git-interpret-trailers) provide exports, path changes and trailers. [CODEOWNERS](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners) routes review but cannot enforce per-commit role boundaries or a pending replacement.
- Adopt [Cucumber Gherkin](https://github.com/cucumber/gherkin) for scenarios and Examples and [Playwright discovery](https://playwright.dev/docs/test-cli) and [reporter events](https://playwright.dev/docs/api/class-reporter) for actual cases and steps. Neither joins our spec IDs, projects and changes of state. [Cucumber.js](https://github.com/cucumber/cucumber-js) would add a second runner and step definitions. Source inspection cannot show execution.
- Use [Actions job results](https://docs.github.com/en/actions/reference/workflows-and-actions/contexts), [run attempts](https://docs.github.com/en/rest/actions/workflow-runs) and [artifacts](https://docs.github.com/en/rest/actions/artifacts). [Playwright merge-reports](https://playwright.dev/docs/test-sharding#merging-reports-from-multiple-shards) combines shards; it cannot tell which base, producer or verifier commit to trust. Keep native reports in CI. Only the comparison with our required producers and Git history needs glue.

## Authority and consequences

000's exemption is historical. **001 needs real RED and a separate test author.** Only the owner can authorize the one-time setup and scoped grader delivery described in the plan. Review the first grader manually against independent evidence; it never certifies itself. Enforce it only from a reviewed base after landing. No future feature inherits write access. Block if a trusted producer or independent review is unavailable.

Sequence the first local probe before shared access. Its behavior belongs to a separate spec. This decision changes no identity, tenancy, service, licensing or product CLI contract.
