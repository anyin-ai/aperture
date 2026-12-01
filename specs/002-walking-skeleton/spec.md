# 002. Walking skeleton

Milestone: M0c. This is the first spec delivered through the full pipeline.

## Outcome

A developer starts the stack and signs in to the web app as any of the seven personas. Each persona lands where its memberships allow. A persona with no membership creates an organization and a workspace. The API enforces every rule the web app shows, and real sign-in through Kratos gives the same result as the persona switcher.

## Risk tier

Tier 2. Sign-in and tenancy. The verifier runs on another model family than the implementer, and the human reads the sign-in and tenancy code in full.

## Scope

- The edge with Oathkeeper, the test issuer and the persona switcher container; Kratos and Mailpit when the stack starts with `--auth ory`.
- The tenancy module in `core-api`: organizations, organization memberships, workspaces, memberships, with row-level security and Keto as a projection.
- Eight API operations, in [openapi/core-api.yaml](../../openapi/core-api.yaml) marked `x-spec: "002"`.
- The web app: sign-in and sign-out, onboarding, the workspace overview, the workspace switcher, renaming a workspace.
- The CLI: `dev seed personas`, `dev login --as`, `auth whoami`, `auth status`, `auth logout`, `admin doctor`. `dev up` seeds the personas by default.

## Non-goals

- Invitations by email, removing a member, changing a role, organization settings.
- API keys, the CLI device flow, Hydra. They arrive with M1.
- Brands, prompts, probes, analytics, crawling, the copilot, MCP.
- Password recovery and account settings beyond what Kratos and Ory Elements provide unchanged.

## Supersedes

- `000 @AC-2`. The root page showed the health of `core-api`. It now shows sign-in, or the overview for a signed-in persona. The health line moves to `/status`.
- `000 @AC-4`. `aperture dev status` now also lists the edge and identity containers.

## Personas

| Persona | Memberships |
|---|---|
| `owner@acme` | Owner of the organization Acme; owner in the workspace Acme Shop |
| `admin@acme` | Admin in Acme Shop |
| `analyst@acme` | Member in Acme Shop |
| `viewer@acme` | Viewer in Acme Shop |
| `agency@orbit` | Owner of the organization Orbit; owner in the workspace Globex; member in Acme Shop |
| `analyst@globex` | Member in Globex |
| `guest` | None |

## Scenarios

Unless a scenario says otherwise, the stack runs in test mode with the seeded personas.

```gherkin
@AC-1 @persona-all
Scenario Outline: Each persona with a membership lands on its workspace
  When "<persona>" signs in with the persona switcher
  Then the page shows the overview of the workspace "<workspace>"
  And the page shows the role "<role>"

  Examples:
    | persona        | workspace | role   |
    | owner@acme     | Acme Shop | owner  |
    | admin@acme     | Acme Shop | admin  |
    | analyst@acme   | Acme Shop | member |
    | viewer@acme    | Acme Shop | viewer |
    | agency@orbit   | Acme Shop | member |
    | analyst@globex | Globex    | member |
```

```gherkin
@AC-2 @persona-guest
Scenario: A persona with no membership sees onboarding
  When "guest" signs in with the persona switcher
  Then the page offers to create an organization and a workspace
  And the page shows no workspace
```

```gherkin
@AC-3 @persona-guest
Scenario: Onboarding creates an organization and a workspace
  Given "guest" is signed in and sees onboarding
  When "guest" submits the organization name "Initech" and the workspace name "Initech Web"
  Then the page shows the overview of the workspace "Initech Web"
  And the page shows the role "owner"
```

```gherkin
@AC-4 @persona-admin
Scenario: An admin renames the workspace
  Given "admin@acme" is signed in to the workspace "Acme Shop"
  When "admin@acme" renames the workspace to "Acme Store"
  Then after a reload the page shows the overview of the workspace "Acme Store"
```

```gherkin
@AC-5 @persona-viewer
Scenario: A viewer sees no rename control
  Given "viewer@acme" is signed in to the workspace "Acme Shop"
  When "viewer@acme" opens the overview
  Then no control to rename the workspace is visible
```

```gherkin
@AC-6 @persona-viewer
Scenario: A viewer is refused a rename through the API
  Given "viewer@acme" is signed in
  When "viewer@acme" sends a rename of the workspace "Acme Shop" through the API
  Then the response status is 403
  And the workspace is still named "Acme Shop"
```

```gherkin
@AC-7 @persona-agency
Scenario: A persona in two workspaces switches between them
  Given "agency@orbit" is signed in and sees the workspace "Acme Shop"
  When "agency@orbit" selects "Globex" in the workspace switcher
  Then the page shows the overview of the workspace "Globex"
  And the page shows the role "owner"
```

```gherkin
@AC-8 @persona-analyst-globex
Scenario: A workspace is invisible to a non-member
  Given "analyst@globex" is signed in
  When "analyst@globex" requests the workspace "Acme Shop" through the API
  Then the response status is 404
```

```gherkin
@AC-9 @persona-analyst-globex
Scenario: The workspace list holds only the caller's workspaces
  Given "analyst@globex" is signed in
  When "analyst@globex" requests the list of workspaces through the API
  Then the list holds "Globex" with the role "member"
  And the list does not hold "Acme Shop"
```

```gherkin
@AC-10 @persona-admin
Scenario: An admin cannot add a member
  Given "admin@acme" is signed in
  When "admin@acme" adds "analyst@globex" to the workspace "Acme Shop" through the API
  Then the response status is 403
```

```gherkin
@AC-11 @persona-owner
Scenario: An owner adds a member
  Given "owner@acme" is signed in
  When "owner@acme" adds "analyst@globex" to the workspace "Acme Shop" as "viewer" through the API
  Then the response status is 201
  And the members of "Acme Shop" include "analyst@globex" with the role "viewer"
```

```gherkin
@AC-12 @persona-none
Scenario: A request without a sign-in is refused
  Given nobody is signed in
  When a request for the list of workspaces is sent through the API
  Then the response status is 401
```

```gherkin
@AC-13 @persona-analyst
Scenario: Signing out ends the session
  Given "analyst@acme" is signed in to the workspace "Acme Shop"
  When "analyst@acme" signs out
  Then the page shows sign-in
  And a request for the list of workspaces through the API returns 401
```

```gherkin
@AC-14 @persona-developer
Scenario: One command starts the stack with the personas
  Given a clean checkout and no Aperture container running
  When the developer runs "aperture dev up"
  Then the command exits with status 0
  And every Aperture container reports healthy
  And the output lists the seven personas as seeded
```

```gherkin
@AC-15 @persona-developer
Scenario: The command line signs in as a persona
  Given the developer has run "aperture dev login --as viewer@acme"
  When the developer runs "aperture auth whoami"
  Then the output shows the persona "viewer@acme"
  And the output shows the workspace "Acme Shop" with the role "viewer"
```

```gherkin
@AC-16 @persona-developer
Scenario: The command line reports when nobody is signed in
  Given the developer has run "aperture auth logout"
  When the developer runs "aperture auth whoami"
  Then the command exits with a non-zero status
  And the output says nobody is signed in
```

```gherkin
@AC-17 @persona-analyst
Scenario: Real sign-in gives the same memberships
  Given the stack runs with "--auth ory" and the seeded personas
  When "analyst@acme" signs in on the sign-in screen with the seeded email and password
  Then the page shows the overview of the workspace "Acme Shop"
  And the page shows the role "member"
```

```gherkin
@AC-18 @persona-guest
Scenario: A new person registers and reaches onboarding
  Given the stack runs with "--auth ory"
  When a person registers on the sign-up screen with a new email and confirms the code from the mail
  Then the page offers to create an organization and a workspace
```

## Open questions

1. **Where the web app gets an email from.** The internal token carries `sub`, scopes and the client kind, and no email. The overview and the member list need one to show. Recommendation: Oathkeeper copies the email from the sign-in session into an `email` claim, and the tenancy module keeps a small `identities` table (id, email) that it updates on each request. This amends ADR 0006 by one claim.
2. **Where a persona in several workspaces lands.** Recommendation: the workspace it used last in this browser, otherwise the first by name. AC-1 relies on "first by name" for `agency@orbit`.
3. **The first owner on a fresh install.** Recommendation: open registration plus onboarding, as AC-18 shows. An `aperture admin` command to close registration comes when an operator asks.
4. **`agency@orbit` changed.** Earlier documents made it an admin of Orbit and a member in Globex. Seeding goes through the API, where creating an organization or a workspace makes the caller its owner. Recommendation: accept owner, as the table above states.
5. **A persona tag for all personas.** AC-1 uses `@persona-all` and AC-12 uses `@persona-none`. Recommendation: allow both in `spec check`.
