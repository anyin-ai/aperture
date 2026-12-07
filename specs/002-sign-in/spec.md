# 002. Sign-in

Milestone: M0c, part 1 of 4. This is the first spec delivered through the full pipeline.

## Outcome

A developer signs in to the web app and the command line as any of the seven personas, without a password, and each surface shows who is signed in. Nobody reaches the API without signing in. Organizations and workspaces do not exist yet; they arrive with spec 003.

## Risk tier

Tier 2. Sign-in.

## Scope

- The edge gains Oathkeeper. In test mode a test issuer proves identity, and a persona switcher at `/dev/login` signs a visitor in as a persona.
- `core-api` trusts only an internal token signed with the edge key set, for the audience `core-api`, that has not expired (ADR 0006). `aperture dev up` generates the edge key set.
- `seeds/personas.yaml`: the seven personas, each with an email on a reserved domain.
- `GET /api/v1/me` returns the caller's identity and email.
- The web app: the root page shows sign-in to a visitor and the signed-in person's email otherwise; sign-out; a `/status` page with the health of `core-api`.
- The command line: `aperture dev login --as <persona>`, `aperture auth whoami`, `aperture auth logout`.

## Non-goals

- Organizations, workspaces, memberships and roles. Spec 003 and spec 004.
- Real sign-in with a password, registration and email. Spec 005.
- `aperture auth status`, `aperture admin doctor`, API keys and the device flow.

## Supersedes

- `000 @AC-2`. The root page showed the health of `core-api`. It now shows sign-in, and the health moves to `/status`. Replaced by `@AC-10`.
- `000 @AC-4`. `aperture dev status` listed four containers. It now lists the edge and identity containers too. Replaced by `@AC-11`.

## Personas

| Persona | Email |
|---|---|
| `owner@acme` | `owner@acme.example` |
| `admin@acme` | `admin@acme.example` |
| `analyst@acme` | `analyst@acme.example` |
| `viewer@acme` | `viewer@acme.example` |
| `agency@orbit` | `agency@orbit.example` |
| `analyst@globex` | `analyst@globex.example` |
| `guest` | `guest@visitor.example` |

## Scenarios

The stack runs in test mode. "Signs in" means through the persona switcher here; spec 005 runs the same scenarios with real sign-in. Scenarios tagged `@mode-test` are about the switcher itself and run only in test mode.

```gherkin
@AC-1 @persona-each
Scenario Outline: Each persona signs in and sees who they are
  Given nobody is signed in
  When "<persona>" signs in
  Then the page shows "<email>"

  Examples:
    | persona        | email                  |
    | owner@acme     | owner@acme.example     |
    | admin@acme     | admin@acme.example     |
    | analyst@acme   | analyst@acme.example   |
    | viewer@acme    | viewer@acme.example    |
    | agency@orbit   | agency@orbit.example   |
    | analyst@globex | analyst@globex.example |
    | guest          | guest@visitor.example  |
```

```gherkin
@AC-2 @persona-visitor @mode-test
Scenario: The persona switcher offers every persona
  Given nobody is signed in
  When the visitor opens "/dev/login"
  Then the page lists the seven personas
```

```gherkin
@AC-3 @persona-visitor
Scenario: A visitor is asked to sign in
  Given nobody is signed in
  When the visitor opens "/"
  Then the page shows sign-in
```

```gherkin
@AC-4 @persona-visitor
Scenario: The API refuses a visitor
  Given nobody is signed in
  When the visitor requests "GET /api/v1/me"
  Then the response status is 401
```

```gherkin
@AC-5 @persona-viewer
Scenario: The API says who is signed in
  Given "viewer@acme" is signed in
  When "viewer@acme" requests "GET /api/v1/me"
  Then the response status is 200
  And the response body has "email" equal to "viewer@acme.example"
```

```gherkin
@AC-6 @persona-analyst
Scenario: Signing out ends the session
  Given "analyst@acme" is signed in and the page shows "analyst@acme.example"
  When "analyst@acme" signs out
  Then the page shows sign-in
  And a request for "GET /api/v1/me" from that browser returns 401
```

```gherkin
@AC-7 @persona-developer
Scenario: The command line signs in as a persona
  Given the developer has run "aperture dev login --as viewer@acme"
  When the developer runs "aperture auth whoami"
  Then the command exits with status 0
  And the output shows "viewer@acme.example"
```

```gherkin
@AC-8 @persona-developer
Scenario: The command line reports when nobody is signed in
  Given the developer was signed in as "viewer@acme" and has run "aperture auth logout"
  When the developer runs "aperture auth whoami"
  Then the command exits with a non-zero status
  And the output says nobody is signed in
```

```gherkin
@AC-9 @persona-developer
Scenario: An unknown persona is refused by name
  Given the personas file does not list "nobody@nowhere"
  When the developer runs "aperture dev login --as nobody@nowhere"
  Then the command exits with a non-zero status
  And the output lists the seven personas
```

```gherkin
@AC-10 @persona-developer
Scenario: The status page shows that core-api is reachable
  Given the stack is running
  When the developer opens "/status"
  Then the page shows "core-api: ok"
```

```gherkin
@AC-11 @persona-developer
Scenario: Status lists the edge and identity containers
  Given the stack is running
  When the developer runs "aperture dev status"
  Then the output lists "postgres", "traefik", "core-api", "web", "oathkeeper", "test-issuer" and "persona-switcher"
  And each is shown as "healthy"
```

Scenarios 12 to 14 send a token to `core-api` from inside the stack, without passing through the edge, as anything on the stack's network could.

```gherkin
@AC-12 @persona-developer @mode-test
Scenario: core-api refuses a token from the test issuer
  Given the test issuer has signed a token for "viewer@acme"
  When the developer sends "GET /api/v1/me" with that token to core-api, bypassing the edge
  Then the response status is 401
```

```gherkin
@AC-13 @persona-developer
Scenario Outline: core-api refuses an internal token it must not trust
  Given the developer has signed an internal token for "viewer@acme" with the edge key set, with "<claim>" set to <value>
  When the developer sends "GET /api/v1/me" with that token to core-api, bypassing the edge
  Then the response status is 401

  Examples:
    | claim | value                    |
    | aud   | "mcp-server"             |
    | iss   | "https://issuer.invalid" |
    | exp   | one second ago           |
```

```gherkin
@AC-14 @persona-developer
Scenario: core-api accepts a token signed with a key added to the edge key set
  Given the developer has added a second key to the edge key set and signed an internal token for "viewer@acme" with it
  When the developer sends "GET /api/v1/me" with that token to core-api, bypassing the edge
  Then the response status is 200
  And the response body has "email" equal to "viewer@acme.example"
```

## Open questions

None that change a scenario. The feasibility checks are in the plan.
