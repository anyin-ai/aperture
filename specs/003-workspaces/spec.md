# 003. Organizations and workspaces

Milestone: M0c, part 2 of 4.

## Outcome

A signed-in person with no workspace creates an organization and its first workspace in one step and becomes their owner. An owner lands on the workspace overview, can rename the workspace, and cannot see a workspace of another organization. Two organizations may use the same workspace name.

Only owners have workspaces after this spec. The other roles arrive with invitations in spec 004.

## Risk tier

Tier 2. Tenancy.

## Scope

- The tenancy module gains organizations, organization memberships, workspaces and memberships, with row-level security. Keto does not enter; it waits for the first spec that shares a single object (ADR 0005).
- Four API operations, marked `x-spec: "003"` in [openapi/core-api.yaml](../../openapi/core-api.yaml).
- The web app: onboarding, the workspace overview at `/o/{organization}/w/{workspace}`, renaming a workspace.
- Seeding: `aperture dev seed personas` creates the organizations and workspaces of the two owner personas through the API, and `aperture dev up` runs it. `aperture dev seed reset` returns the stack to the seeded state.
- `aperture auth whoami` also shows the caller's workspaces.

## Non-goals

- Inviting people, the roles admin, member and viewer, the member list, the workspace switcher. Spec 004.
- A second workspace in an organization, deleting or archiving anything, organization settings.
- Real sign-in and registration. Spec 005.

## Supersedes

None. The scenarios of spec 002 still hold: a signed-in person still sees their email.

## Personas

| Persona | After seeding |
|---|---|
| `owner@acme` | Owner of the organization Acme and of its workspace Acme Shop |
| `agency@orbit` | Owner of the organization Orbit and of its workspace Globex |
| `admin@acme`, `analyst@acme`, `viewer@acme`, `analyst@globex`, `guest` | No organization and no workspace |

## Scenarios

Scenarios share the seeded state and leave it as they found it. A scenario tagged `@changes-seed` changes it, and the harness runs `aperture dev seed reset` after that scenario only.

```gherkin
@AC-1 @persona-each
Scenario Outline: An owner lands on their workspace
  Given nobody is signed in
  When "<persona>" signs in
  Then the page shows the overview of the workspace "<workspace>"
  And the page shows the role "owner"
  And the address ends with "<address>"

  Examples:
    | persona      | workspace | address               |
    | owner@acme   | Acme Shop | /o/acme/w/acme-shop   |
    | agency@orbit | Globex    | /o/orbit/w/globex     |
```

```gherkin
@AC-2 @persona-guest
Scenario: A person with no workspace sees onboarding
  Given nobody is signed in
  When "guest" signs in
  Then the page offers to create an organization and a workspace
  And the page shows no workspace
```

```gherkin
@AC-3 @persona-guest @changes-seed
Scenario: Onboarding creates an organization and its first workspace
  Given "guest" is signed in and sees onboarding
  When "guest" submits the organization name "Initech" and the workspace name "Initech Web"
  Then the page shows the overview of the workspace "Initech Web"
  And the page shows the role "owner"
```

```gherkin
@AC-4 @persona-guest
Scenario: A taken organization name is refused and nothing is created
  Given "guest" is signed in and sees onboarding
  When "guest" submits the organization name "Acme" and the workspace name "Second Shop"
  Then the page says the organization name is taken
  And the page still offers to create an organization and a workspace
```

```gherkin
@AC-5 @persona-guest @changes-seed
Scenario: Two organizations may use the same workspace name
  Given "guest" is signed in and sees onboarding
  When "guest" submits the organization name "Initech" and the workspace name "Acme Shop"
  Then the page shows the overview of the workspace "Acme Shop"
  And the address ends with "/o/initech/w/acme-shop"
```

```gherkin
@AC-6 @persona-owner @changes-seed
Scenario: An owner renames the workspace
  Given "owner@acme" is signed in and sees the overview of "Acme Shop"
  When "owner@acme" renames the workspace to "Acme Store"
  Then after a reload the page shows the overview of the workspace "Acme Store"
```

```gherkin
@AC-7 @persona-owner
Scenario: A write without the client header is refused
  Given "owner@acme" is signed in and reads the workspace "Acme Shop" through the API with status 200
  When "owner@acme" sends a rename of "Acme Shop" through the API without the "X-Aperture-Client" header
  Then the response status is 403
  And the workspace is still named "Acme Shop"
```

```gherkin
@AC-8 @persona-owner
Scenario: A workspace of another organization is invisible
  Given "owner@acme" is signed in and reads the workspace "Acme Shop" through the API with status 200
  When "owner@acme" requests the workspace "Globex" through the API
  Then the response status is 404
```

```gherkin
@AC-9 @persona-agency
Scenario: The workspace list holds only the caller's workspaces
  Given "agency@orbit" is signed in
  When "agency@orbit" requests the list of workspaces through the API
  Then the list holds "Globex" with the role "owner"
  And the list does not hold "Acme Shop"
```

```gherkin
@AC-10 @persona-developer
Scenario: One command starts the stack with the seeded workspaces
  Given a clean checkout and no Aperture container running
  When the developer runs "aperture dev up"
  Then the command exits with status 0
  And the output lists the workspaces "Acme Shop" and "Globex" as seeded
```

```gherkin
@AC-11 @persona-developer @changes-seed
Scenario: Reset returns to the seeded state
  Given "owner@acme" has renamed the workspace "Acme Shop" to "Acme Store"
  When the developer runs "aperture dev seed reset"
  Then the command exits with status 0
  And "owner@acme" sees the overview of the workspace "Acme Shop" after signing in
```

```gherkin
@AC-12 @persona-developer
Scenario: The command line shows the caller's workspaces
  Given the developer has run "aperture dev login --as owner@acme"
  When the developer runs "aperture auth whoami"
  Then the output shows "owner@acme.example"
  And the output shows the workspace "Acme Shop" with the role "owner"
```

## Decisions recorded here

- **Registration and the first owner.** Registration is open. Whoever signs in without a workspace sees onboarding and owns what they create.
- **Where a person lands.** On their workspace. With several, on the first by name.
- **Slugs.** An organization's slug is unique across the install. A workspace's slug is unique within its organization.

## Open questions

None that change a scenario. The feasibility checks are in the plan.
