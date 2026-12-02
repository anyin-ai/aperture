# 001. Delivery tooling

Milestone: M0b.

## Outcome

A developer can scaffold a spec, check it, lock its acceptance tests, start a role in an isolated worktree, check that each role stayed in its lane, and get a scorecard and a review packet. From here on every spec is delivered through the pipeline in [ADR 0003](../../docs/adr/0003-agent-delivery.md) and [ADR 0010](../../docs/adr/0010-role-separation.md).

## Risk tier

Tier 2. This is the tooling that grades every later change.

## Delivery

Under the bootstrap exemption in [ADR 0009](../../docs/adr/0009-delivery-tooling.md): the RED gate does not apply and a human reads all of the code. A separate verifier session still writes `verification.md`. The tooling cannot grade itself, so it is verified by tests that run it against fixture specs: a good one and one broken in each way a scenario below names.

## Scope

- `aperture dev spec new|check|lock`
- `aperture dev role start|check`
- `aperture dev verify spec <NNN>` with `--json` and `--packet`
- `aperture dev doctor`
- CI checks: `scenario-trace`, `acceptance-integrity`, the RED proof, the anti-cheat scan, `role-separation`. Each is built and run from the merge base.
- The checks live in `tools/delivery/`, apart from product code. The shared acceptance-test harness lives in `tests/acceptance/_harness/`.
- `quality/thresholds.yaml`, `quality/dependencies.yaml`, `quality/review-rules.yaml`, and the pull request template with the eight review-packet sections.
- The Playwright project in `tests/acceptance/` with the Given, When, Then step markers.

## Non-goals

- Launching agents. A human starts each session; the tooling prepares the worktree and checks the result.
- A separate GitHub identity per role. ADR 0010 defers it.
- Mutation testing for the web app. It arrives with spec 002.
- Running scenarios by sign-in mode. The mode tags are parsed here; the second mode arrives with spec 005.
- Automatic mapping of diff hunks to scenarios. That is the verifier's judgment.

## Supersedes

None.

## Scenarios

In every scenario the developer works in a checkout that contains the fixture specs.

```gherkin
@AC-1 @persona-developer
Scenario: A new spec is scaffolded with the next number
  Given the highest spec number is 005
  When the developer runs "aperture dev spec new brand-catalog"
  Then the folder "specs/006-brand-catalog" exists
  And it contains "spec.md" and "plan.md" with every required heading
```

```gherkin
@AC-2 @persona-developer
Scenario: A well-formed spec passes the check
  Given the fixture spec "good"
  When the developer runs "aperture dev spec check good"
  Then the command exits with status 0
```

```gherkin
@AC-3 @persona-developer
Scenario: A scenario with two Whens is refused
  Given the fixture spec "two-whens"
  When the developer runs "aperture dev spec check two-whens"
  Then the command exits with a non-zero status
  And the output names the scenario tag and "exactly one When"
```

```gherkin
@AC-4 @persona-developer
Scenario: A scenario without a tag is refused
  Given the fixture spec "missing-tag"
  When the developer runs "aperture dev spec check missing-tag"
  Then the command exits with a non-zero status
  And the output names the scenario title and the missing tag
```

```gherkin
@AC-5 @persona-developer
Scenario: A word outside the glossary is refused
  Given the fixture spec "banned-word", which says "tenant" for a workspace
  When the developer runs "aperture dev spec check banned-word"
  Then the command exits with a non-zero status
  And the output names the word and the glossary word to use
```

```gherkin
@AC-6 @persona-developer
Scenario: A scenario with no test is reported
  Given the fixture spec "untested", where "@AC-2" has no acceptance test
  When the developer runs "aperture dev spec check untested"
  Then the command exits with a non-zero status
  And the output names "@AC-2" as having no test
```

```gherkin
@AC-7 @persona-developer
Scenario: A test with no scenario is reported
  Given the fixture spec "orphan-test", where one test cites "@AC-9" and no such scenario exists
  When the developer runs "aperture dev spec check orphan-test"
  Then the command exits with a non-zero status
  And the output names the test file and "@AC-9"
```

```gherkin
@AC-8 @persona-developer
Scenario: Tests that are proven RED are locked
  Given the fixture spec "red", where every test fails on an assertion at the first step that needs something the spec adds
  When the developer runs "aperture dev spec lock red"
  Then the command exits with status 0
  And "acceptance.lock" lists each test file with its hash
  And it records the base commit, the harness hash and the test runner version
```

```gherkin
@AC-9 @persona-developer
Scenario: A test that already passes is not locked
  Given the fixture spec "already-green", where one test passes
  When the developer runs "aperture dev spec lock already-green"
  Then the command exits with a non-zero status
  And the output names the passing test
  And no "acceptance.lock" is written
```

```gherkin
@AC-10 @persona-developer
Scenario: A test that fails before reaching the spec's own behavior is not locked
  Given the fixture spec "setup-error", where one test fails at a step that needs nothing the spec adds
  When the developer runs "aperture dev spec lock setup-error"
  Then the command exits with a non-zero status
  And the output names the test and the step that failed
```

```gherkin
@AC-11 @persona-developer
Scenario: A changed locked test is reported
  Given the fixture spec "tampered", where one test differs from its lock
  When the developer runs "aperture dev spec check tampered"
  Then the command exits with a non-zero status
  And the output names the changed file
```

```gherkin
@AC-12 @persona-developer
Scenario: A superseding spec replaces an earlier test
  Given the fixture spec "superseder", which lists "good @AC-1" under "Supersedes"
  And it adds a replacement test and its lock records that the test for "good @AC-1" is retired
  When the developer runs "aperture dev spec check superseder"
  Then the command exits with status 0
```

```gherkin
@AC-13 @persona-developer
Scenario: A test author's directory holds only what the role may read
  Given the checkout contains "services/", "apps/" and "specs/"
  When the developer runs "aperture dev role start test-author good"
  Then a new directory exists that contains "specs/" and "tests/acceptance/"
  And it contains no "services/", no "apps/" and no git history of them
  And the output prints the line to start an agent with
```

```gherkin
@AC-14 @persona-developer
Scenario: A commit outside its role's paths is refused
  Given a branch where a commit with "Role: implementer" changes a file in "tests/acceptance/"
  When the developer runs "aperture dev role check"
  Then the command exits with a non-zero status
  And the output names the commit, the role and the path
```

```gherkin
@AC-15 @persona-developer
Scenario: A commit without a role is refused
  Given a branch where one commit has no "Role" trailer
  When the developer runs "aperture dev role check"
  Then the command exits with a non-zero status
  And the output names the commit
```

```gherkin
@AC-16 @persona-developer
Scenario: Two roles in one session are refused
  Given a branch where an implementer commit and a verifier commit carry the same "Session" trailer
  When the developer runs "aperture dev role check"
  Then the command exits with a non-zero status
  And the output names both commits and the shared session
```

```gherkin
@AC-17 @persona-developer
Scenario: A Tier 2 verifier on the implementer's model family is refused
  Given a Tier 2 fixture spec whose implementer and verifier commits name models of one family
  When the developer runs "aperture dev role check"
  Then the command exits with a non-zero status
  And the output names the family and both commits
```

```gherkin
@AC-18 @persona-developer
Scenario: The scorecard has one entry per check
  Given the fixture spec "good" with reports from every check
  When the developer runs "aperture dev verify spec good --json"
  Then "verification.json" has one entry per check
  And each entry has a status, a metric, a threshold, evidence, a rerun command and a route
```

```gherkin
@AC-19 @persona-developer
Scenario: A metric below its threshold fails the scorecard
  Given the fixture spec "low-mutation", whose mutation score is below the threshold for its tier
  When the developer runs "aperture dev verify spec low-mutation --json"
  Then the command exits with a non-zero status
  And the failing entry is routed to "IMPL"
```

```gherkin
@AC-20 @persona-developer
Scenario: Few mutants are listed, not gated
  Given the fixture spec "few-mutants", with four mutants of which two survived
  When the developer runs "aperture dev verify spec few-mutants --json"
  Then the command exits with status 0
  And the entry lists the two surviving mutants for the verifier
```

```gherkin
@AC-21 @persona-developer
Scenario: The packet has the eight sections in order
  Given the fixture spec "good" with "verification.json" and "verification.md"
  When the developer runs "aperture dev verify spec good --packet"
  Then the output has the eight review-packet sections in the order "AGENTS.md" gives
  And the section "Not verified" says "none"
```

```gherkin
@AC-22 @persona-developer
Scenario: A new skip marker is flagged
  Given a branch that adds a skip marker to a test
  When the developer runs "aperture dev verify spec good --json"
  Then the anti-cheat entry fails
  And its evidence names the file and the line
```

```gherkin
@AC-23 @persona-developer
Scenario: Doctor names what is missing
  Given Docker is not running
  When the developer runs "aperture dev doctor"
  Then the command exits with a non-zero status
  And the output names Docker and how to fix it
```

```gherkin
@AC-24 @persona-developer
Scenario: A harness error inside a Then is not RED
  Given the fixture spec "harness-error", where one test throws inside a Then step before any assertion runs
  When the developer runs "aperture dev spec lock harness-error"
  Then the command exits with a non-zero status
  And the output names the test and says the failure is not an assertion
```

```gherkin
@AC-25 @persona-developer
Scenario: A spec without tests passes while it is only approved
  Given the fixture spec "approved-only", which has scenarios, no tests and no lock
  When the developer runs "aperture dev spec check approved-only"
  Then the command exits with status 0
  And the output shows the state "approved"
```

```gherkin
@AC-26 @persona-developer
Scenario: An edited superseded test is refused
  Given the fixture spec "superseder", which lists "good @AC-1" under "Supersedes"
  And the earlier test for "good @AC-1" has been edited
  When the developer runs "aperture dev spec check superseder"
  Then the command exits with a non-zero status
  And the output says a superseded test is replaced, not edited
```

```gherkin
@AC-27 @persona-developer
Scenario: A retired test stops running when its replacement is delivered
  Given the fixture spec "superseder" is delivered and retires the test for "good @AC-1"
  When the developer runs "aperture dev verify spec good --json"
  Then the entry for the acceptance tests lists "good @AC-1" as retired by "superseder"
  And the replacement test is listed as run
```

```gherkin
@AC-28 @persona-developer
Scenario: A repair with an accepted dispute is allowed
  Given the fixture spec "repaired", where one locked test changed
  And "disputes.md" has an entry for that test marked accepted
  When the developer runs "aperture dev spec check repaired"
  Then the command exits with status 0
```

```gherkin
@AC-29 @persona-developer
Scenario: A repair without an accepted dispute is refused
  Given the fixture spec "tampered", where one locked test changed
  And "disputes.md" has an entry for that test that is not marked accepted
  When the developer runs "aperture dev spec check tampered"
  Then the command exits with a non-zero status
  And the output names the changed file and the missing acceptance
```

```gherkin
@AC-30 @persona-developer
Scenario: A delivery without a verification of its last commit is refused
  Given a delivery branch whose "verification.md" names a commit before the last implementer commit
  When the developer runs "aperture dev role check"
  Then the command exits with a non-zero status
  And the output names the last implementer commit as unverified
```

```gherkin
@AC-31 @persona-developer
Scenario: A commit for another spec is refused
  Given a branch for the spec "good" where one commit carries "Spec: other"
  When the developer runs "aperture dev role check"
  Then the command exits with a non-zero status
  And the output names the commit and both specs
```

```gherkin
@AC-32 @persona-developer
Scenario: A maintenance pull request needs no spec
  Given a branch that changes only "README.md", with commits that carry "Role: maintainer" and no "Spec"
  When the developer runs "aperture dev role check"
  Then the command exits with status 0
  And the output shows the kind "maintenance"
```

```gherkin
@AC-33 @persona-developer
Scenario: A maintenance pull request may not touch a scenario
  Given a branch with "Role: maintainer" commits that changes a scenario in a "spec.md"
  When the developer runs "aperture dev role check"
  Then the command exits with a non-zero status
  And the output names the file and says the change needs a spec pull request
```

## Open questions

1. **Where the Gherkin parser runs.** Recommendation: decide by the check in the plan. Use the Rust crate if it meets the adoption bar; otherwise the Cucumber project's parser inside the Playwright project, called by the CLI.
2. **How a model family is known.** `role check` must map a model id to a family. Recommendation: the `model_families` table in `quality/roles.yaml`, which the maintainer extends; an unknown model id fails with a message that says to add it.
3. **Whether the test pull request needs a human.** Recommendation: yes, a glance and a merge, until the RED proof has been right for ten specs in a row.
