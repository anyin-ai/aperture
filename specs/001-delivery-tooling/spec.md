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
- A local verifier wrapper that records which checkout produced each report. A developer can see which files the scorecard used, including with `--reports`, and why a report was refused.
- `aperture dev doctor`
- CI checks: `scenario-trace`, `acceptance-integrity`, the RED proof, the anti-cheat scan, `role-separation`. Each is built and run from the merge base.
- The checks live in `tools/delivery/`, apart from product code. The shared acceptance-test harness lives in `tests/acceptance/_harness/`.
- `quality/thresholds.yaml`, `quality/dependencies.yaml`, `quality/review-rules.yaml`, and the pull request template with the eight review-packet sections.
- The Playwright project in `tests/acceptance/` with the Given, When, Then step markers.
- Glossary diagnostics in scenario titles and steps. A developer can see which words need a decision about meaning, which name the wrong product concept explicitly, and where to look in the [glossary](../../docs/glossary.md).

## Non-goals

- Launching agents. A human starts each session; the tooling prepares the worktree and checks the result.
- A separate GitHub identity per role. ADR 0010 defers it.
- Mutation testing for the web app. It arrives with spec 002.
- Running scenarios by sign-in mode. The mode tags are parsed here; the second mode arrives with spec 005.
- Automatic mapping of diff hunks to scenarios. That is the verifier's judgment.
- Inferring meaning from nearby words, rewriting a spec, or checking the contents of quoted literals and inline code.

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

In AC-41 through AC-47, A and B stand for full Git commit IDs. The [verifier wrapper](plan.md#binding-reports-to-a-checkout) runs the existing tools. A run starts before the first tool runs and has its own output directory. The manifest records what those tools wrote.

```gherkin
@AC-41 @persona-developer
Scenario: A fresh run leaves unrelated reports alone
  Given a clean checkout of "good" at A and an unrelated "fresh/unit/old.xml" with a known SHA-256
  And the tools will write passing reports including two unit files and a nested SARIF file
  When the developer runs the verifier wrapper for "good" with output root "fresh"
  Then the wrapper exits with status 0 and prints a new run ID, A and the merge base
  And the manifest lists only this run's outputs with their producer, relative path and SHA-256
  And "fresh/unit/old.xml" still has its original SHA-256 and is absent from the manifest
```

```gherkin
@AC-42 @persona-developer
Scenario: An explicit directory selects the reports the scorecard uses
  Given a passing run for "good" at HEAD in "fresh" and unrelated reports in the default directory
  When the developer runs "aperture dev verify spec good --reports fresh --json"
  Then the command exits with status 0
  And the output and "verification.json" show the same ten checks, commit, base and run ID
  And the listed paths and SHA-256 values match exactly the files produced in that run
```

```gherkin
@AC-43 @persona-developer
Scenario Outline: An earlier run cannot become evidence for a new checkout
  Given a passing run for "good" at A
  And HEAD advanced to B through <change> without another run
  When the developer runs "aperture dev verify spec good --json"
  Then the command exits with status 1 and names expected B, produced A and how to rerun the wrapper
  And "verification.json" shows failure without crediting A's results

  Examples:
    | change                                   |
    | a source edit                            |
    | a merge bringing in changes from main    |
    | only verification.md and a held-out test |
```

```gherkin
@AC-44 @persona-developer
Scenario Outline: The active run must be complete and unchanged
  Given a passing run for "good" followed by <change>
  When the developer runs "aperture dev verify spec good --json"
  Then the command exits with status 1 and shows the affected input, route "IMPL" and "<reason>"
  And the anti-cheat entry still shows its independent result

  Examples:
    | change                                               | reason          |
    | removal of the producer record                       | unbound         |
    | replacement of a unit XML file with other passing XML | digest mismatch |
    | an extra nested SARIF JSON file inside the active run | unexpected file |
    | deletion of a replacement scenario's acceptance XML   | missing file    |
    | a mutation producer record naming another run ID      | mixed run       |
    | a different resolved merge base                       | wrong base      |
```

```gherkin
@AC-45 @persona-developer
Scenario Outline: A cached pass cannot override the selected reports
  Given a passing "verification.json" for "good" at the same HEAD and base
  And <condition>
  When the developer runs "aperture dev verify spec good <options>"
  Then the command exits with status 1 and the diagnostic names the selected directory and "<reason>"
  And "verification.json" records failure and no passing packet is printed

  Examples:
    | condition                                 | options                  | reason          |
    | the default run's unit XML changed        | --packet                 | digest mismatch |
    | "other" contains an unbound copy          | --packet --reports other | unbound         |
    | "other" was produced at an earlier commit | --packet --reports other | wrong commit    |
```

```gherkin
@AC-46 @persona-developer
Scenario: A fresh run after verification distinguishes a waived proof
  Given "verification.md" for "001-delivery-tooling" names A and B adds only verifier files
  And the stored scorecard describes A, the wrapper completed successfully at B and ADR 0009 waives RED
  When the developer runs "aperture dev verify spec 001 --packet"
  Then the command exits with status 0 and shows the eight sections in order
  And "Scorecard and provenance" names verified change A, tested checkout B and B's run ID
  And "red-proof" shows "skip" and "Not verified" names the bootstrap waiver instead of "none"
```

```gherkin
@AC-47 @persona-developer
Scenario Outline: An interrupted run cannot revive an earlier pass
  Given an earlier passing run for "good" and <condition>
  When the developer runs the verifier wrapper for "good" again with the same output root
  Then the wrapper exits with status 1 and names "<reason>"
  And the verifier-controlled active record for this worktree and canonical output root is absent

  Examples:
    | condition                                      | reason           |
    | HEAD changes during the unit run                | checkout changed |
    | the linter exits before producing its report    | incomplete run   |
    | the converter receives an older mutation output | unbound          |
```

The maintainer approved a one-time migration of `checkout.ts` and its matching support hash **only after this amendment lands**. The [plan](plan.md#fixture-migration) records the exact boundary.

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

### Glossary diagnostics

The distinction in AC-5 is **for a workspace**. `Given a Workspace is called a tenant` explicitly names the concept and its alias. The command exits 1 and reports `use "Workspace"`, not `use "Organization"`. A name such as `acme-marketing` and the fact that it holds a brand do not establish that meaning. AC-34 covers that case.

```gherkin
@AC-34 @persona-developer
Scenario: A possible product name needs a human decision
  Given an otherwise valid fixture spec "ambiguous" with scenario "@AC-1" titled "Greeting a tenant"
  And its Given reads `a tenant "acme-marketing" that holds one brand`
  When the developer runs "aperture dev spec check ambiguous"
  Then the command exits with status 0
  And the output shows "warning[glossary]" for "tenant" at both the title and the step, each with its file, line and "@AC-1"
  And the output points to "docs/glossary.md" and says "Organization" for the owner of workspaces, "Workspace" for the unit of data and permissions, or keep the database term
  And the output contains no instruction to replace "tenant" unconditionally
```

```gherkin
@AC-35 @persona-developer
Scenario Outline: An explicit product alias has a correction
  Given an otherwise valid fixture spec "alias" with a step saying "<declaration>"
  When the developer runs "aperture dev spec check alias"
  Then the command exits with status 1
  And the output shows one "error[glossary]" with the file, line, scenario tag, "<alias>", the instruction to use "<word>" and "docs/glossary.md"
  And the output shows no warning for that same occurrence

  Examples:
    | declaration                                | alias       | word         |
    | the web app calls an Organization a tenant | tenant      | Organization |
    | a developer calls the Probe an LLM request | LLM request | Probe        |
    | an Invitation is called an invite link     | invite link | Invitation   |
    | the Workspace is called a tenant.          | tenant      | Workspace    |
```

```gherkin
@AC-36 @persona-developer
Scenario Outline: The developer can decide whether a technical term describes a product concept
  Given an otherwise valid fixture spec "wording" with a step saying "<text>"
  When the developer runs "aperture dev spec check wording --only glossary"
  Then the command exits with status 0
  And the output shows one "warning[glossary]" with the file, line, scenario tag, "<phrase>" and "docs/glossary.md"
  And the output suggests "<word>" only for "<meaning>" and says to keep the name for "<technical>"

  Examples:
    | text                                         | phrase      | word       | meaning                             | technical            |
    | an LLM request is recorded                   | LLM request | Probe      | one prompt sent to one surface      | a provider request   |
    | an invite link is sent                       | invite link | Invitation | an offer of a role in one workspace | the URL in the email |
    | a Probe includes an LLM request              | LLM request | Probe      | one prompt sent to one surface      | a provider request   |
    | a Probe is not called an LLM request         | LLM request | Probe      | one prompt sent to one surface      | a provider request   |
    | no developer calls a Probe an LLM request    | LLM request | Probe      | one prompt sent to one surface      | a provider request   |
```

```gherkin
@AC-37 @persona-developer
Scenario: Technical names, literals and code are not glossary mistakes
  Given a valid fixture spec "technical" with the unquoted phrases "tenant isolation by workspace_id", "LLM request body" and "URL of the invite link" in its steps
  And the last step contains the literal "a Workspace is called a tenant", the literal “LLM request” and the inline code `invite link`
  And that step also says "an LLM call is recorded" outside those spans
  When the developer runs "aperture dev spec check technical"
  Then the command exits with status 0
  And the only glossary diagnostic is a "warning[glossary]" for "LLM call" on the last line suggesting "Probe" only for one prompt sent to one surface
```

```gherkin
@AC-38 @persona-developer
Scenario: Advice does not hide a failure
  Given the fixture spec "two-whens" with a scenario titled "Recording an LLM request"
  When the developer runs "aperture dev spec check two-whens"
  Then the command exits with status 1
  And the output shows both "warning[glossary]" for "LLM request" and the error "exactly one When"
```

```gherkin
@AC-39 @persona-developer
Scenario Outline: Only a glossary error prevents an otherwise valid RED proof
  Given the fixture spec "red" with no lock and a scenario titled "<title>"
  And its test fails on the expected assertion at the first step needing the new command
  When the developer runs "aperture dev spec lock red"
  Then the command exits with status <exit>
  And the output shows "<diagnostic>" for "tenant"
  And the file "acceptance.lock" <result>

  Examples:
    | title                                 | exit | diagnostic        | result                                 |
    | Greeting a tenant                     | 0    | warning[glossary] | exists and records the RED test's hash |
    | A Workspace is called a tenant        | 1    | error[glossary]   | does not exist                         |
```

```gherkin
@AC-40 @persona-developer
Scenario Outline: The scorecard retains advice without counting it as a failure
  Given the fixture spec "good" with passing reports for every check and one scenario titled "<title>"
  When the developer runs "aperture dev verify spec good --json"
  Then the command exits with status <exit>
  And the output and "verification.json" show "<status>" for "spec-check" with route "SPEC" and evidence containing "<diagnostic>" for "tenant"
  And the entry counts <errors> errors

  Examples:
    | title                                    | exit | status | diagnostic        | errors |
    | Greeting a tenant                        | 0    | pass   | warning[glossary] | 0      |
    | A developer calls the Workspace a tenant | 1    | fail   | error[glossary]   | 1      |
```

## Decisions recorded here

- **Where the Gherkin parser runs.** The check in the plan decides. The Rust crate is used if it meets the adoption bar; otherwise the Cucumber project's parser runs inside the Playwright project and the CLI calls it.
- **How a model family is known.** `role check` maps a model id to a family through the `model_families` table in `quality/roles.yaml`, which the maintainer extends. An unknown model id fails with a message that says to add it.
- **The test pull request needs a human.** A glance and a merge, until the RED proof has been right for ten specs in a row.
- **AC-5 only, before delivery of [#25](https://github.com/anyin-ai/aperture/pull/25).** The maintainer authorized a one-time exception to the separate test-author repair PR required by ADRs 0009 and 0010. Record the accepted dispute separately. The implementer may then repair only the AC-5 test and its hash in a dedicated commit, leaving the shared fixture unchanged. The seven new bootstrap tests are separate from that repair. The final delivery requires fresh independent verification and a full human read. The [plan](plan.md#ac-5-delivery-prerequisite) records the limits.

## Open questions

None.
