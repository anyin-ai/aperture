# 0006. Edge and identity

Status: accepted

## Context

Sign-in, sessions, OAuth and API keys are not Aperture's product, so they are adopted (ADR 0000). Tests need to sign in as any persona in milliseconds without a real login flow, and that shortcut must not exist in anything we ship. An earlier draft put the persona switcher inside the web app and kept a separate hand-written edge rule file for tests, so the shipped image contained a switch and the two rule files could drift.

## Decision

- **Edge.** Traefik terminates TLS and routes. Ory Oathkeeper proves who is calling and signs a short-lived internal token. The routes are a short fixed table, and a policy check rejects any overlap:

  | Path | Goes to | Sign-in |
  |---|---|---|
  | `GET /api/v1/health` | `core-api` | None |
  | `/api/v1/*` | `core-api` | Required |
  | The Kratos public self-service paths, under one prefix | Kratos | None |
  | `/dev/login` | The persona switcher, in the test overlay only | None |
  | Everything else | The web app, which serves its public config at `/config.json` | None |

  The Kratos admin interface is never routed.
- **People** sign in through Ory Kratos, rendered with Ory Elements. **Machines** (API keys, the CLI device flow, MCP connectors) use Ory Hydra, from M1.
- **The internal token** carries `sub`, `email`, `scopes` and the client kind (session, API key, service). Oathkeeper copies `email` from the sign-in session, and only a verified address; a token for an API key or a service has none. The test issuer emits the email in the same place the Kratos session does, so one template reads both. It carries no workspace and no role (ADR 0005). `scopes` is the OAuth scope list of a Hydra token and never an input to authorization in `core-api`; `x-required-role` is the only authorization vocabulary (ADR 0005).
- **The internal token's contract.** Oathkeeper's `id_token` mutator signs it, and nothing else signs a token `core-api` accepts.

  | Field | Value |
  |---|---|
  | `iss` | The edge's issuer URL, one fixed value per install |
  | `aud` | `core-api`. A later service that verifies edge tokens gets its own audience. |
  | `exp` | 60 seconds after issue |
  | `iat` | The time of issue |
  | `jti` | A random identifier per token, logged by `core-api` with each request |
  | `kid` (header) | The id of the signing key in the edge key set |

  `core-api` accepts a token only if its `kid` names a key in the edge key set, its signature verifies with that key under the one pinned algorithm, `iss` is the edge's issuer, `aud` contains `core-api`, and `exp` has not passed. Anything else is 401, with no detail in the body. A token signed by the test issuer is therefore refused when it reaches `core-api` without passing through Oathkeeper, in every mode. `core-api` depends only on the key set's URL and these claim names, never on headers specific to Oathkeeper, so another issuer of the same token can replace it.
- **The edge key set.** `aperture dev up` generates the edge's private key set once per checkout, beside the Postgres password, in untracked local state readable only by the developer, and Compose mounts it into Oathkeeper as a file. A deployed install supplies the same file through a mounted secret named by a `*_FILE` variable; it is never in YAML or in the repository. The test issuer's signing key is generated the same way and is a separate key set. `core-api` reads the public half from Oathkeeper's key set endpoint and caches keys by `kid`, fetching again when it meets an unknown `kid`.
- **Rotating the edge key.** A key is rotated by adding one: the new key is appended to the key set, so verifiers learn it; it is then moved first, so Oathkeeper signs with it; the old key is removed once every token it signed has expired and every cache has refreshed. No step stops the stack, and a compromised key is retired by the same three steps done at once.
- **Who an identity is.** An identity is keyed by the kind of issuer plus `sub`. For a person, `sub` is the Kratos identity id. Email is display data, updated when it changes and never used as a key.
- **Showing people.** The tenancy module keeps `identities` (id, email), written when a token shows an email it has not stored. The member list and `GET /api/v1/me` read it, so `core-api` never calls Kratos to render a screen.
- **Fake the key, keep the lock.** In test mode a test issuer (mock-oauth2-server) replaces Kratos and Hydra as the proof of identity. Everything after that proof is identical: the same Oathkeeper, the same signed token, the same checks in `core-api`. No service knows which mode is running.
- **One rule template.** Both Oathkeeper rule files are rendered from one template whose only variable is the list of authenticators. A policy check asserts they differ in nothing else.
- **The persona switcher** at `/dev/login` is a small container in the test overlay, routed only there. The web image is identical in every mode and contains no switch.
- **Parity between modes** means the same claim names, the same scopes and client kind, and the same `email` for one persona. `sub` differs between modes and nothing depends on its value: a stack runs in one mode and is seeded in that mode, and tests find people by email.
- **Guards.** The test overlay binds to the local machine only, and its signing keys are generated per checkout and used by nothing else. Deployed configuration contains no test issuer, no switcher route and no trust in a test key; a policy check on rendered config and `aperture admin doctor` both fail on any of the three.
- **Cross-site requests.** The API accepts session cookies, so every state-changing request needs a JSON content type and a custom header, with `SameSite=Lax` cookies.
- **Services.** Each worker and `mcp-server` has its own client-credentials identity. Calls carry `acting_for`: the identity, the workspace, and a reference to the workflow run or agent session that `core-api` itself created for that person. `core-api` verifies the reference and its expiry, checks the action against the list allowed for that service, and re-checks the person's membership at call time. A valid service token without such a reference is refused. `mcp-server` validates tokens issued for itself and never forwards them.
- **The `acting_for` reference** is a random 128-bit value stored on the run or session row, never the row's id, which is a time-ordered UUIDv7. It is bound to the one service client allowed to present it, expires with the run's or session's maximum duration, and `core-api` logs every use with the service, the identity and the action. It is a recorded exception to ADR 0000: delegation is hand-built, because no adopted candidate fits (see *Alternatives considered*).
- **API keys** are machine callers inside a workspace. Each is an identity of issuer kind `api_key` holding a membership with one of the four roles (ADR 0005), so the same lookup and the same `x-required-role` decide for a key as for a person. Revoking a key deletes its membership. How the edge turns an `apk_` key into an internal token, and how long it may cache that answer, is decided with Hydra in M1; that cache lifetime is the documented bound on revocation.
- **The collector** is not behind Oathkeeper. Beacons carry a public site key; log uploads are signed with a per-site key pair.

## Alternatives considered

- **A gateway we write.** Rejected by ADR 0000.
- **An auth-mode switch inside services or the web app.** Rejected: a switch that exists can ship switched on.
- **Keycloak for people and machines.** Covers the device flow and client registration and releases often. Not chosen: it replaces Kratos and Hydra but not Oathkeeper or Keto, and gives up Ory Elements. Revisit if the Hydra check for MCP fails.
- **Delegation by RFC 8693 token exchange in Hydra.** The adopted standard for `acting_for`. Not available: Hydra does not implement token exchange.
- **Delegation by Keycloak token exchange.** Implements RFC 8693. Rejected with the rest of Keycloak, above.
- **A signed delegation assertion minted by `core-api`.** Rejected: a second token format with its own keys and rotation, for semantics a stored, expiring, service-bound reference already gives.
- **`scopes` as a second authorization vocabulary for API keys.** Rejected: it would make two authorities again, the problem ADR 0005 fixed for people.
- **No `aud`, or an unpinned issuer, on the internal token.** Rejected: any future service trusting the edge key would accept a token minted for `core-api`, and a test-issuer token sent straight to `core-api` would pass in test mode.

## Consequences

- Open-source Ory released twice in the thirteen months to December 2026. It meets the adoption bar of ADR 0000, with a thin margin that ADR records.
- Kratos has no screens of its own. If Ory Elements does not work, the fallback is the separate reference self-service UI, which is one more container and its own routes.
- Several claims here rest on behavior not yet checked against the current releases. They are listed under *Verify first* in `docs/architecture.html` and are settled by spikes before spec 002 is implemented.
- The web app learns who the caller is from `GET /api/v1/me`, never from Kratos directly, so it behaves the same in both modes.
