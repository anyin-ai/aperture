# 005. Real sign-in

Milestone: M0c, part 4 of 4.

## Outcome

With the stack started for real sign-in, a person signs in with an email and a password, and a new person registers, confirms a code sent by email and reaches onboarding. Everything specs 002 to 004 describe behaves the same as with the persona switcher.

## Risk tier

Tier 2. Sign-in.

## Scope

- `aperture dev up --auth ory` starts Kratos and Mailpit in place of the test issuer and the persona switcher.
- The web app's sign-in, sign-up and sign-out screens, rendered with Ory Elements.
- Seeding with real sign-in creates the personas in Kratos, already verified, with generated passwords kept in untracked local state.
- `aperture dev login --as <persona>` signs in through Kratos with the seeded password.

## Non-goals

- Password recovery, account settings and second factors beyond what Kratos and Ory Elements provide unchanged.
- Closing registration. Registration is open; an operator switch comes when an operator asks.
- API keys, the device flow, Hydra.

## Supersedes

None.

## Scenarios

Every scenario here runs with `--auth ory` only and is tagged `@mode-ory`. The scenarios of specs 002 to 004 that are not tagged `@mode-test` also run in this mode; the plan lists how.

Scenarios share the seeded state and leave it as they found it. A scenario tagged `@changes-seed` changes it, and the harness runs `aperture dev seed reset` after that scenario only.

```gherkin
@AC-1 @persona-analyst @mode-ory
Scenario: A person signs in with email and password
  Given nobody is signed in
  When "analyst@acme" signs in on the sign-in screen with the seeded email and password
  Then the page shows the overview of the workspace "Acme Shop"
  And the page shows the role "member"
```

```gherkin
@AC-2 @persona-analyst @mode-ory
Scenario: A wrong password is refused
  Given nobody is signed in
  When "analyst@acme" submits the sign-in screen with the seeded email and a wrong password
  Then the page shows sign-in with a message that the credentials are wrong
  And a request for "GET /api/v1/me" from that browser returns 401
```

```gherkin
@AC-3 @persona-visitor @mode-ory @changes-seed
Scenario: A new person confirms their email and reaches onboarding
  Given the visitor has registered on the sign-up screen with a new email and a password
  When the visitor enters the code from the email they were sent
  Then the page offers to create an organization and a workspace
```

```gherkin
@AC-4 @persona-visitor @mode-ory @changes-seed
Scenario: An unconfirmed email cannot reach the API
  Given the visitor has registered on the sign-up screen with a new email and a password
  When the visitor requests "GET /api/v1/me" from that browser without entering the code
  Then the response status is 401
```

```gherkin
@AC-5 @persona-developer @mode-ory
Scenario: One command starts the stack with real sign-in
  Given a clean checkout and no Aperture container running
  When the developer runs "aperture dev up --auth ory"
  Then the command exits with status 0
  And the output lists "kratos" and "mailpit" as healthy
  And the output lists neither "test-issuer" nor "persona-switcher"
```

```gherkin
@AC-6 @persona-developer @mode-ory
Scenario: The command line signs in as a persona with real sign-in
  Given the stack runs with "--auth ory" and the developer has run "aperture dev login --as viewer@acme"
  When the developer runs "aperture auth whoami"
  Then the output shows "viewer@acme.example"
  And the output shows the workspace "Acme Shop" with the role "viewer"
```

## Decisions recorded here

- **An unconfirmed email cannot sign in.** AC-4 asserts it. Invitations match on a verified email, so an unverified identity must not reach the API.

## Open questions

None.
