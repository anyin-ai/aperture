# 004. Invitations and roles

Milestone: M0c, part 3 of 4.

## Outcome

A workspace owner invites a person by email with a role. The person sees the invitation after signing in and joins only by accepting it. Each of the four roles sees and may do what its role allows, and a person in two workspaces switches between them.

## Risk tier

Tier 2. Tenancy and authorization.

## Scope

- Invitations: an owner creates one, the invited person lists and accepts their own. Nobody is added to a workspace without accepting.
- The roles admin, member and viewer take effect: an admin renames and sees the members, a member and a viewer do neither.
- Four API operations, marked `x-spec: "004"` in [openapi/core-api.yaml](../../openapi/core-api.yaml).
- The web app: the member list and the invite form on the overview, a pending invitation shown after sign-in, the workspace switcher.
- Seeding gains the invitations and their acceptance, so every persona has the memberships below.

## Non-goals

- Sending the invitation by email. The invitation is shown in the web app; email arrives with the notifier in M5.
- Declining or withdrawing an invitation, removing a member, changing a role.
- Inviting someone to an organization.

## Supersedes

- `003 @AC-9`. The workspace list of `agency@orbit` held only Globex. It now also holds Acme Shop. Replaced by `@AC-12`.

## Personas

| Persona | After seeding |
|---|---|
| `owner@acme` | Owner in Acme Shop |
| `admin@acme` | Admin in Acme Shop |
| `analyst@acme` | Member in Acme Shop |
| `viewer@acme` | Viewer in Acme Shop |
| `agency@orbit` | Owner in Globex; member in Acme Shop |
| `analyst@globex` | Member in Globex |
| `guest` | None |

## Scenarios

Scenarios share the seeded state and leave it as they found it. A scenario tagged `@changes-seed` changes it, and the harness runs `aperture dev seed reset` after that scenario only.

```gherkin
@AC-1 @persona-each
Scenario Outline: Each persona lands on its workspace with its role
  Given nobody is signed in
  When "<persona>" signs in
  Then the page shows the overview of the workspace "<workspace>"
  And the page shows the role "<role>"

  Examples:
    | persona        | workspace | role   |
    | admin@acme     | Acme Shop | admin  |
    | analyst@acme   | Acme Shop | member |
    | viewer@acme    | Acme Shop | viewer |
    | agency@orbit   | Acme Shop | member |
    | analyst@globex | Globex    | member |
```

```gherkin
@AC-2 @persona-owner @changes-seed
Scenario: An owner invites a person
  Given "owner@acme" is signed in and sees the overview of "Acme Shop"
  When "owner@acme" invites "analyst@globex.example" as "viewer"
  Then the page lists a pending invitation for "analyst@globex.example" as "viewer"
  And the member list does not include "analyst@globex.example"
```

```gherkin
@AC-3 @persona-analyst-globex @changes-seed
Scenario: An invited person sees the invitation
  Given "owner@acme" has invited "analyst@globex.example" to "Acme Shop" as "viewer"
  When "analyst@globex" signs in
  Then the page shows an invitation to the workspace "Acme Shop" as "viewer"
```

```gherkin
@AC-4 @persona-analyst-globex @changes-seed
Scenario: Accepting an invitation adds the workspace
  Given "owner@acme" has invited "analyst@globex.example" to "Acme Shop" as "viewer"
  And "analyst@globex" is signed in and sees the invitation
  When "analyst@globex" accepts the invitation
  Then the page shows the overview of the workspace "Acme Shop"
  And the page shows the role "viewer"
```

```gherkin
@AC-5 @persona-viewer @changes-seed
Scenario: An invitation cannot be accepted by someone else
  Given "owner@acme" has invited "analyst@globex.example" to "Acme Shop" as "admin"
  And "viewer@acme" is signed in and reads the workspace "Acme Shop" through the API with status 200
  When "viewer@acme" accepts that invitation through the API
  Then the response status is 404
```

```gherkin
@AC-6 @persona-admin
Scenario: An admin cannot invite
  Given "admin@acme" is signed in and reads the workspace "Acme Shop" through the API with status 200
  When "admin@acme" invites "analyst@globex.example" to "Acme Shop" as "viewer" through the API
  Then the response status is 403
```

```gherkin
@AC-7 @persona-admin @changes-seed
Scenario: An admin renames the workspace
  Given "admin@acme" is signed in and sees the overview of "Acme Shop"
  When "admin@acme" renames the workspace to "Acme Store"
  Then after a reload the page shows the overview of the workspace "Acme Store"
```

```gherkin
@AC-8 @persona-viewer
Scenario: A viewer sees no rename control
  Given "viewer@acme" is signed in
  When "viewer@acme" opens the overview of "Acme Shop"
  Then the page shows the overview of the workspace "Acme Shop"
  And no control to rename the workspace is visible
```

```gherkin
@AC-9 @persona-viewer
Scenario: A viewer is refused a rename through the API
  Given "viewer@acme" is signed in and reads the workspace "Acme Shop" through the API with status 200
  When "viewer@acme" sends a rename of "Acme Shop" through the API
  Then the response status is 403
  And the workspace is still named "Acme Shop"
```

```gherkin
@AC-10 @persona-admin
Scenario: An admin sees the members
  Given "admin@acme" is signed in
  When "admin@acme" opens the overview of "Acme Shop"
  Then the member list shows "owner@acme.example" as "owner" and "viewer@acme.example" as "viewer"
  And the member list shows five members
```

```gherkin
@AC-11 @persona-analyst
Scenario: A member does not see the members
  Given "analyst@acme" is signed in
  When "analyst@acme" opens the overview of "Acme Shop"
  Then the page shows the overview of the workspace "Acme Shop"
  And no member list is visible
```

```gherkin
@AC-12 @persona-agency
Scenario: The workspace list holds every workspace of the caller
  Given "agency@orbit" is signed in
  When "agency@orbit" requests the list of workspaces through the API
  Then the list holds "Globex" with the role "owner"
  And the list holds "Acme Shop" with the role "member"
```

```gherkin
@AC-13 @persona-agency
Scenario: A person in two workspaces switches between them
  Given "agency@orbit" is signed in and sees the overview of "Acme Shop"
  When "agency@orbit" selects "Globex" in the workspace switcher
  Then the page shows the overview of the workspace "Globex"
  And the page shows the role "owner"
```

```gherkin
@AC-14 @persona-analyst-globex
Scenario: A member of one organization cannot see another's workspace
  Given "analyst@globex" is signed in and reads the workspace "Globex" through the API with status 200
  When "analyst@globex" requests the workspace "Acme Shop" through the API
  Then the response status is 404
```

## Decisions recorded here

- **Consent.** A person joins a workspace only by accepting an invitation, or by creating the workspace. No operation adds a member directly.
- **Who an invitation is for.** The signed-in identity whose verified email equals the invited email. Creating an invitation answers the same way whether or not that email has an account.

## Open questions

1. **How long an invitation lasts.** Recommendation: fourteen days. No scenario depends on it; an expired invitation is refused like one that does not exist.
