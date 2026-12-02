# 005. Real sign-in: plan

## What enters

| Kind | Enters |
|---|---|
| Operations | None |
| Screens | Sign-in with email and password, sign-up, the code screen |
| Commands | `aperture dev up --auth ory`; `aperture dev login --as` and `aperture dev seed personas` work with real sign-in |
| Containers | Kratos and Mailpit, with `--auth ory` |
| Files | The Kratos configuration and identity schema in `deploy/ory/` |

Not entering: Hydra.

## Running earlier scenarios in this mode

The acceptance runner has two projects, one per sign-in mode, selected by the `@mode-test` and `@mode-ory` tags. An untagged scenario runs in both. The harness's "signs in" step uses the persona switcher in one and the sign-in screen with the seeded password in the other. No test carries a skip marker.

For this spec's delivery, the untagged scenarios of specs 002 to 004 run in both modes. Afterwards they run in test mode on every pull request and in both modes nightly.

## Seeding

With `--auth ory`, `aperture dev seed personas` first creates each persona in Kratos, already verified, with a generated password written to untracked local state. It then signs in as each persona and runs the same API calls as in test mode.

A persona's `sub` is whatever Kratos assigns. Nothing in the seed file or in a test depends on its value: tests find people by email and workspaces by name.

## Checks this spec switches on

| Check | Asserts |
|---|---|
| Claim shape in both modes | A token from the test issuer and one from Kratos carry the same claim names, scopes and client kind, and for one persona the same email. Timestamps, token ids and `sub` are excluded. |
| Rule template | The two rendered Oathkeeper rule files differ only in what the template varies |
| Only a verified email | An identity with an unverified email gets no session at the edge |
| Kratos admin interface | It is not reachable through the edge |
| No password in the repository | The seed file and the tracked configuration hold none |

## Verify before implementing

| Claim | If false |
|---|---|
| Ory Elements and the Next.js middleware work against self-hosted Kratos on one origin, with no build-time public variable | Use the separate reference self-service UI: one more container and its routes |
| Kratos can create an identity that is already verified, with a password, through its admin interface | Seed through the registration flow and read the code from Mailpit |
| Kratos can refuse a session to an unverified identity | Refuse it in the Oathkeeper rule |
| The command line can sign in to Kratos with an email and a password without a browser | `dev login --as` opens the sign-in screen with the email filled in |

Record each answer in ADR 0006 before the implementer starts.

## Order of work

1. The spikes above.
2. Kratos, Mailpit and the `ory` profile; the route for Kratos's public paths.
3. The sign-in, sign-up and code screens.
4. Seeding and `dev login --as` with real sign-in.
5. The second runner project, and the earlier scenarios in both modes.
