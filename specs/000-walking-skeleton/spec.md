# 000 — Walking skeleton and the persona switcher

Milestone: M0. Scope and exit criterion come from the implementation plan. This spec turns the exit criterion into scenarios. The human approves the scenarios before any acceptance test or code is written.

## Outcome

A developer can start Aperture on a clean machine, seed the six personas, and in the web app sign in as each persona. Each persona lands on the screen its membership allows. Authorization is enforced by the API, not only by the UI.

## Risk tier

Tier 2. The spec covers authentication and tenancy, so the full pipeline applies: the L4 auth suite, a second verifier from another model family, at least 85% mutation score on changed lines, and a full code read of the auth and tenancy paths.

## Scope

- Bootstrap: `aperture dev up`, `aperture dev seed users`, and `aperture dev verify m0`, in test auth mode and in `--auth ory` mode.
- Personas: the six personas in the glossary, with the memberships in `seeds/personas.yaml`.
- Web app: `/dev/login` persona switcher, the workspace switcher, the workspace overview with live data, and onboarding for a persona with no memberships.
- API: `GET /me` and `GET /workspaces`, with the membership role on each workspace. Authorization is checked on every request.
- Verification: `verification.json` for M0, and the review packet for the M0 PR.

## Non-goals

- Workspace settings, brand and prompt management, probes, analytics, crawling, the copilot, MCP, and the CLI's product commands beyond `auth` and `admin doctor`.
- Billing, invitations by email, and password reset beyond what Kratos provides out of the box.
- Any auth mode other than `test` and `ory`.

## Acceptance scenarios

Each scenario has one persona, one `When`, and a `Then` that names an observable outcome. Every scenario becomes one ordinary Playwright or API test.

```gherkin
@AC-1 @persona-analyst
Scenario: Member lands on the workspace overview
  Given the stack is running in test auth mode with the seeded personas
  When "analyst@acme" signs in at /dev/login
  Then the page shows the overview of the workspace "Acme Shop"
  And the role shown for "Acme Shop" is "member"
```

```gherkin
@AC-2 @persona-viewer
Scenario: Viewer sees no actions
  Given "viewer@acme" is signed in to the workspace "Acme Shop"
  When they open the overview
  Then no action control is visible on the page
```

```gherkin
@AC-3 @persona-viewer
Scenario: Viewer is refused a write
  Given "viewer@acme" is signed in to the workspace "Acme Shop"
  When they send a write request to the workspace "Acme Shop" through the API
  Then the API responds with status 403
  And the response body names no workspace data
```

```gherkin
@AC-4 @persona-guest
Scenario: Guest sees onboarding
  Given "guest" has no memberships
  When "guest" signs in at /dev/login
  Then the page offers to create an organization and a workspace
  And the page shows no workspace
```

```gherkin
@AC-5 @persona-agency
Scenario: Agency persona switches between workspaces
  Given "agency@orbit" is a member of the workspaces "Acme Shop" and "Globex"
  When "agency@orbit" selects "Globex" in the workspace switcher
  Then the overview shows the workspace "Globex"
  And the overview no longer shows "Acme Shop"
```

```gherkin
@AC-6 @persona-agency
Scenario: Cross-organization read is refused
  Given "agency@orbit" is signed in with the workspace "Globex" selected
  When they request the workspace "Acme Shop" through the API
  Then the API responds with status 404
```

```gherkin
@AC-7 @persona-none
Scenario: Clean machine boots and seeds
  Given a machine with Docker and no Aperture containers
  When the developer runs "aperture dev up" and then "aperture dev seed users"
  Then both commands exit with status 0
  And every service reports healthy
```

```gherkin
@AC-8 @persona-none
Scenario: M0 verification passes in test mode
  Given the stack from AC-7 is running in test auth mode
  When the developer runs "aperture dev verify m0"
  Then "verification.json" lists every M0 check as passing against "quality/thresholds.yaml"
```

```gherkin
@AC-9 @persona-none
Scenario: M0 verification passes with real Ory
  Given the stack is running in "ory" auth mode with the seeded personas
  When the developer runs "aperture dev verify m0 --auth ory"
  Then "verification.json" lists every M0 check as passing against "quality/thresholds.yaml"
```

```gherkin
@AC-10 @persona-analyst
Scenario: Test and Ory modes issue the same claims
  Given "analyst@acme" has signed in through the test issuer
  And "analyst@acme" has signed in through Kratos
  When the downstream token from each sign-in is compared
  Then the claims are identical field by field
```

## Open questions

1. **Write endpoint for AC-3.** M0 has no write endpoint yet. Proposal: `PATCH /workspaces/{id}` exists, runs its authorization check, and returns 403 for a viewer. Its body is not implemented until a later milestone. Needs a decision before the acceptance test is written.
2. **Persona tag for AC-7 to AC-9.** The scenarios use `@persona-none` because the operator is not a persona. Proposal: keep `@persona-none` and do not add "operator" to the glossary.
3. **Membership role in the token.** AC-10 assumes the role is mirrored into the token, as the glossary says. Confirm that the role claim is part of the parity check.

## Review packet

The M0 PR carries the review packet with one quoted Then per scenario, as the implementation plan requires. This spec does not replace it.
