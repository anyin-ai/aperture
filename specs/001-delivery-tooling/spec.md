# 001. Delivery tooling

M0b · Proposed replacement of an approved, undelivered spec. Human merge of this amendment and the separate maintainer alignment in the [plan](plan.md) must precede test work. Implementation waits for the reviewed test merge.

## Outcome

A developer can see which scenarios actually ran, which change the verifier read and which CI run tested the final tip. A rejected change shows the case, commit or producer that needs attention.

## Risk tier

Tier 2. This grades later changes. Full human read, separate verifier on a different model family, no RED exemption.

## Scope

Four checks under [ADR 0014](../../docs/adr/0014-delivery-checks.md): scenario trace, role and path integrity, RED proof and verification freshness. Git holds the reviewed tests; Playwright and native CI supply observations. The owner judges meaning and decides whether to merge.

## Non-goals

No `aperture` changes, scaffolder, agent launcher, source heuristics, hash lock, report store, packet generator or new product behavior. Local probe before shared access is sequencing only.

## Supersedes

None. This amendment replaces undelivered criteria only.

## Historical dispositions

All 40 earlier criteria are accounted for below. The [approved text at f2aa318](https://github.com/anyin-ai/aperture/blob/f2aa318624e2c038cc0912b279944d032e80dcfe/specs/001-delivery-tooling/spec.md) includes #41. No 001 test reached `main`; this amendment retires no running test. Reserve 1–47, including unused 34–40. Only the fenced scenarios below enter trace. #25 at `8f620c3` stays frozen; its fixture migration grants no permission here.

| Earlier criterion | Disposition and reason |
|---|---|
| `001 @AC-1` | Retired: author the two Markdown files directly. |
| `001 @AC-2`, `001 @AC-3`, `001 @AC-4`, `001 @AC-25` | Replaced by 48: parse before expecting tests. |
| `001 @AC-5` | Retired: the reviewer judges glossary usage in context. |
| `001 @AC-6`, `001 @AC-7` | Replaced by 49–50: compare actual cases in both directions. |
| `001 @AC-8`, `001 @AC-9`, `001 @AC-10`, `001 @AC-24` | Replaced by 53–54: observe failure before accepting tests into Git. |
| `001 @AC-11`, `001 @AC-14`, `001 @AC-26` | Replaced by 51: protect the entire reviewed suite, including old tests. |
| `001 @AC-12`, `001 @AC-27` | Replaced by 55: change the required suite only with passing replacements. |
| `001 @AC-13` | Retired: owner prepares and inspects a history-free export. |
| `001 @AC-15`, `001 @AC-16`, `001 @AC-17`, `001 @AC-31`, `001 @AC-32`, `001 @AC-33` | Replaced by 52: compare commits across handoffs and enforce a distinct maintenance path. |
| `001 @AC-18`, `001 @AC-19`, `001 @AC-20` | Retired: native jobs enforce thresholds and show survivors; no merged scorecard. |
| `001 @AC-21` | Retired: the verifier writes all eight sections directly. |
| `001 @AC-22` | Replaced by 50: check actual skips; verifier reads the diff for intent. |
| `001 @AC-23` | Retired: diagnostics belong to the separate CLI work in ADR 0011. |
| `001 @AC-28`, `001 @AC-29` | Replaced by 56: independent repair proof in addition to consent. |
| `001 @AC-30` | Replaced by 57: any later non-verifier change invalidates the verdict. |
| `001 @AC-41`, `001 @AC-42` | Replaced by 58: select fresh outputs by producer and attempt; no directory selector. |
| `001 @AC-43`, `001 @AC-46` | Replaced by 57–59: distinguish verified change and tested tip; remove the waiver. |
| `001 @AC-44`, `001 @AC-45`, `001 @AC-47` | Replaced by 59–60: refuse mixed, incomplete or stale evidence without a cache. |

## Scenarios

“Review” means the [same command](plan.md#review-command) on each named local Git fixture. Each pair differs only as stated. Letters denote full commit IDs. A case like `900/@AC-1/2/ory` names spec, tag, Examples row and project. The fixtures use local fakes only.

```gherkin
@AC-48 @persona-developer
Scenario Outline: A spec can be reviewed before its tests exist
  Given a spec PR for 900 with one scenario and no tests
  And a copy with <change>
  When the developer reviews both
  Then the original prints "approved on merge" for 900 and exits 0
  And the copy names the scenario and "<reason>" and exits 1

  Examples:
    | change                 | reason           |
    | a second When          | exactly one When |
    | no criterion tag       | missing @AC      |
    | two persona tags       | one persona      |
    | a repeated scenario ID | duplicate        |
```

```gherkin
@AC-49 @persona-developer
Scenario Outline: Discovery must match the spec even when counts agree
  Given a two-row outline in 900 with both projects required
  And a copy where discovery <change>
  When the developer reviews both
  Then the original lists all four passing cases and exits 0
  And the copy prints "discovery" and "<detail>" and exits 1

  Examples:
    | change                                  | detail           |
    | omits the second ory case               | 900/@AC-1/2/ory  |
    | repeats row 1 in place of row 2 in test | duplicate        |
    | substitutes @AC-10 for @AC-1            | @AC-10           |
    | puts row 2 in spec 901                  | 901/@AC-1/2/ory  |
    | adds a second tag to a title            | one criterion    |
```

```gherkin
@AC-50 @persona-developer
Scenario Outline: Discovery alone cannot satisfy a required case
  Given both copies discover "900/@AC-1/2/ory" exactly once
  And only the second execution has <result> for that case
  When the developer reviews both
  Then the original prints "passed" for that case and exits 0
  And the copy names the case and "<result>" and exits 1

  Examples:
    | result           |
    | missing          |
    | duplicate        |
    | skipped          |
    | expected failure |
    | retry            |
    | wrong project    |
```

```gherkin
@AC-51 @persona-developer
Scenario Outline: A delivery cannot rewrite the rules it faces
  Given a valid delivery for 901 replacing a required test in 900
  And a copy where implementer commit X changes "<path>" and a later commit restores it
  When the developer reviews both
  Then the original prints "delivery 901" and exits 0
  And the copy names X, "implementer" and "<path>" and exits 1

  Examples:
    | path                                      |
    | tests/acceptance/900-old/old.spec.ts      |
    | tests/acceptance/901-new/fixture.ts       |
    | tests/acceptance/playwright.config.ts     |
    | quality/roles.yaml                        |
    | .github/workflows/ci.yml                  |
```

```gherkin
@AC-52 @persona-developer
Scenario Outline: One kind and one set of role boundaries apply throughout a PR
  Given a README-only maintenance PR with the maintainer role and no Spec trailer
  And another otherwise valid PR with <change>
  When the developer reviews both
  Then the first prints "maintenance" and exits 0
  And the second names the offending commit and "<reason>" and exits 1

  Examples:
    | change                                             | reason       |
    | a maintenance edit to a scenario                   | spec.md      |
    | test and implementation commits together           | mixed        |
    | a second spec in a spec PR                         | Spec         |
    | a missing Role trailer                             | Role         |
    | a verifier using the merged test author's session  | Session      |
    | a Tier 2 verifier in the implementer's family      | family       |
    | a Tier 2 verifier with an unmapped model           | unknown      |
```

```gherkin
@AC-53 @persona-developer
Scenario: A new test exposes a missing observation on the base
  Given the base command prints "ready" and exits 0
  And the new scenario also requires "version 2" in that output
  When the developer reviews the test PR against that base
  Then the output names the base, the passing "ready" assertion and the failing "version 2" assertion in the next step
  And it shows "RED" and "pending on merge" for the case and exits 0
```

```gherkin
@AC-54 @persona-developer
Scenario Outline: Only the first new observation can prove RED
  Given a test PR with the assertion failure of scenario 53
  And a copy with <change> instead
  When the developer reviews both
  Then the original prints "RED" and exits 0
  And the copy names the case and "<reason>" and exits 1

  Examples:
    | change                              | reason          |
    | the new assertion passes            | already passed  |
    | the earlier ready assertion fails   | earlier step    |
    | a throw inside the new step         | no assertion    |
    | a test timeout                      | timed out       |
    | a missing inner fixture executable  | setup           |
    | a run against the proposed delivery | wrong base      |
```

```gherkin
@AC-55 @persona-developer
Scenario: Replacements take effect together
  Given a maintenance PR where 900 has two required cases and 901 has pending replacements for both
  And one delivery fails the second replacement and another passes both
  When the developer reviews all three PRs
  Then the maintenance review lists both old cases as required and both new cases as pending and exits 0
  And the failed delivery names the failing case, keeps both old cases required on main and exits 1
  And the passing delivery lists both new passes and both retirements on merge and exits 0
```

```gherkin
@AC-56 @persona-developer
Scenario Outline: Consent alone cannot repair a required test
  Given a one-test repair authorized on main with fresh RED on the recorded pre-feature revision and a pass on current main
  And a copy with <change>
  When the developer reviews both
  Then the original names the repaired case and both revisions and exits 0
  And the copy names the case and "<reason>" and exits 1

  Examples:
    | change                           | reason          |
    | consent only on the repair PR    | no consent      |
    | a second file edited             | outside dispute |
    | the previous test's RED evidence | wrong test      |
    | a failure on current main        | regression      |
```

```gherkin
@AC-57 @persona-developer
Scenario Outline: A verdict must cover the last change outside verifier work
  Given a delivery verified at A followed by <change> at C and fresh CI at the tip
  And a copy with a new verifier verdict naming C instead of A
  When the developer reviews both
  Then the original prints "unverified" and C and exits 1
  And the copy prints "verified" and C and exits 0

  Examples:
    | change                              |
    | an implementer fix                  |
    | a clean merge bringing in main      |
    | a base update confined to test data |
```

```gherkin
@AC-58 @persona-developer
Scenario: A verifier commit changes the checkout that needs CI
  Given a delivery verified at A with verdict and held-out tests added at B
  And protected workflow W ran every required producer on merge M of current base D and head B in run 71 attempt 2
  When the developer reviews the delivery
  Then the output distinguishes verified A, head B, base D, merge M, workflow W, run 71 and attempt 2
  And it names each successful producer and its native evidence and exits 0
```

```gherkin
@AC-59 @persona-developer
Scenario Outline: Passing reports from another run cannot satisfy this delivery
  Given the complete run of scenario 58
  And a copy whose acceptance evidence differs in <field> alone
  When the developer reviews both
  Then the original prints "acceptance" and its current run and exits 0
  And the copy names "acceptance" and the expected and observed <field> and exits 1

  Examples:
    | field    |
    | head     |
    | base     |
    | merge    |
    | workflow |
    | run      |
    | attempt  |
    | producer |
    | digest   |
```

```gherkin
@AC-60 @persona-developer
Scenario Outline: A previous success gives no credit to an incomplete attempt
  Given a successful delivery run and a newer attempt at the same tip
  And the newer attempt has <problem> for required producer "unit"
  When the developer reviews each attempt as it completes
  Then the first prints "unit" and its native result and exits 0
  And the second names its attempt, "unit" and "<problem>" and exits 1

  Examples:
    | problem          |
    | skipped job      |
    | cancelled job    |
    | advisory job     |
    | missing report   |
    | malformed report |
    | failed result    |
```

## Open questions

None affecting these examples. The [plan](plan.md) lists feasibility checks and stop conditions.
