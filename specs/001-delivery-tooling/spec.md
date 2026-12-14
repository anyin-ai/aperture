# 001. Delivery tooling

Milestone: M0b.

## Outcome

A developer can scaffold a spec, check it, lock its acceptance tests, start a role in an isolated worktree, check that each role stayed in its lane, and get a scorecard and a review packet. From here on every spec is delivered through the pipeline in [ADR 0003](../../docs/adr/0003-agent-delivery.md) and [ADR 0010](../../docs/adr/0010-role-separation.md).

A developer can see which submitted assertion failed against the base product and why a local lock alone cannot prove RED.

## Risk tier

Tier 2. This is the tooling that grades every later change.

## Delivery

Under the bootstrap exemption in [ADR 0009](../../docs/adr/0009-delivery-tooling.md): the RED gate does not apply and a human reads all of the code. A separate verifier session still writes `verification.md`. The tooling cannot grade itself, so it is verified by tests that run it against fixture specs: a good one and one broken in each way a scenario below names.

Qualify trusted assertion execution first for the CLI, then for every sign-in case before making the check required for sign-in. An unsupported case cannot pass at either stage.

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

### Proving RED against the base product

The local lock in AC-8 records a candidate. A developer can generate it in a full checkout or a test author's export. The examples below use a protected runner and grader unless a failure says otherwise. The developer can request the CI check in a local fixture with separate attempts.

```gherkin
@AC-48 @persona-developer
Scenario Outline: A temporary checkout change cannot turn a passing test RED
  Given the developer has <directory> with a passing "audit.spec.ts" and no lock
  And the checkout supplies a failing version of <file> only between input capture and the end of execution
  When the developer runs "aperture dev spec lock fresh"
  Then the command exits with status 1 and names "audit.spec.ts" as passing
  And no "acceptance.lock" is written

  Examples:
    | directory          | file       |
    | a full checkout    | the test   |
    | an isolated export | the test   |
    | a full checkout    | its helper |
    | an isolated export | its helper |
```

```gherkin
@AC-49 @persona-developer
Scenario: A local lock is not a trusted assertion result
  Given the developer has committed the local lock for "red" with matching test and harness hashes
  And the test supplies the command output as a literal
  When the developer runs "aperture dev spec lock red --check --base main" in a full checkout
  Then the command exits with status 1 and names the test and "unsupported assertion"
  And "acceptance.lock" has its original SHA-256
```

```gherkin
@AC-50 @persona-developer
Scenario: The submitted CLI assertion fails against the base product
  Given the developer has a matching lock for the approved "frobnicate" CLI example
  And the base product offers "dev --help" but has no "dev frobnicate" command
  When the developer runs "aperture dev spec lock frobnicate --check --base main"
  Then the command exits with status 0 and prints "RED"
  And the output names the submitted test file, its SHA-256 and the failing Then line
  And the output shows the passed control, expected status 0 and observed status 2
  And the output names the checkout commit, merge base, product digest and execution ID
```

```gherkin
@AC-51 @persona-developer
Scenario: A passing committed test cannot be replaced during checking
  Given the developer has a matching lock for a supported test that passes against the base
  And the working copy supplies failing source only while the runner is executing
  When the developer runs "aperture dev spec lock fresh --check --base main"
  Then the command exits with status 1 and names the committed test and "test passes"
  And "acceptance.lock" has its original SHA-256
```

```gherkin
@AC-52 @persona-developer
Scenario: Repeating a binding check starts an independent execution
  Given the developer has a passing "red-proof" check for one test pull request at commit H with execution ID A
  When the developer requests "red-proof" again for H
  Then the check passes and shows a different execution ID and attempt
  And both records list the same protected runner, grader, input and product digests
  And the runtime records show distinct instances, read-only inputs and separate writable scratch space
```

```gherkin
@AC-53 @persona-developer
Scenario Outline: A report cannot substitute for a trusted assertion
  Given the developer has a matching lock and a previous report claiming RED
  And <condition>
  When the developer requests "red-proof" for that test pull request
  Then the check fails and names the spec and "<reason>"
  And the check reports no binding RED

  Examples:
    | condition                                                   | reason                |
    | the submitted file also imports a custom helper              | unsupported assertion |
    | the protected runner or its architecture is unavailable      | isolation unavailable |
    | the runtime cannot enforce read-only inputs                  | isolation unavailable |
    | the checkout writer can still modify the staged support data | isolation unavailable |
    | only another attempt at the same commit supplied evidence    | wrong invocation      |
    | the CLI observation agrees but the matcher result is missing | assertion unverified  |
    | the earlier control failed                                  | earlier step failed   |
    | the runner stopped before the case finished                  | incomplete execution  |
```

```gherkin
@AC-54 @persona-developer
Scenario Outline: The support file actually opened by the runner stays immutable
  Given the developer has <directory> with a test that passes only when it reads "72" from "number.txt"
  And the staged file contains "72" and the original checkout stays unchanged
  And a process with the checkout owner's permissions requests a temporary change to "71" at the staged path during execution
  When the developer runs "aperture dev spec lock fresh"
  Then the command exits with status 1 and names the test as passing
  And the independent fixture records a denied change and a read of "72"
  And no "acceptance.lock" is written

  Examples:
    | directory          |
    | a full checkout    |
    | an isolated export |
```

### Spec state, retirement and role checks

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

## Decisions recorded here

- **Where the Gherkin parser runs.** The check in the plan decides. The Rust crate is used if it meets the adoption bar; otherwise the Cucumber project's parser runs inside the Playwright project and the CLI calls it.
- **How a model family is known.** `role check` maps a model id to a family through the `model_families` table in `quality/roles.yaml`, which the maintainer extends. An unknown model id fails with a message that says to add it.
- **The test pull request needs a human.** A glance and a merge, until the RED proof has been right for ten specs in a row.

## Open questions

None.
