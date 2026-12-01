# 0006. Edge and identity

Status: accepted

## Context

Sign-in, sessions, OAuth and API keys are not Aperture's product, so they are adopted (ADR 0000). Tests need to sign in as any persona in milliseconds without a real login flow, and that shortcut must not exist in anything we ship. An earlier draft put the persona switcher inside the web app and kept a separate hand-written edge rule file for tests, so the shipped image contained a switch and the two rule files could drift.

## Decision

- **Edge.** Traefik terminates TLS and routes. Ory Oathkeeper proves who is calling and signs a short-lived internal token. `/api/v1/*` goes to `core-api`; everything else goes to the web app, which serves its public config at `/config.json`. A policy check rejects overlapping routes.
- **People** sign in through Ory Kratos, rendered with Ory Elements. **Machines** (API keys, the CLI device flow, MCP connectors) use Ory Hydra, from M1.
- **The internal token** carries `sub`, `email`, `scopes` and the client kind (session, API key, service). Oathkeeper copies `email` from the sign-in session; a token for an API key or a service has none. It carries no workspace and no role (ADR 0005). Oathkeeper has one catch-all rule per upstream.
- **Showing people.** The tenancy module keeps `identities` (id, email), written when a token shows an email it has not stored. The member list and `GET /api/v1/me` read it, so `core-api` never calls Kratos to render a screen.
- **Fake the key, keep the lock.** In test mode a test issuer (mock-oauth2-server) replaces Kratos and Hydra as the proof of identity. Everything after that proof is identical: the same Oathkeeper, the same signed token, the same checks in `core-api`. No service knows which mode is running.
- **One rule template.** Both Oathkeeper rule files are rendered from one template whose only variable is the list of authenticators. A policy check asserts they differ in nothing else.
- **The persona switcher** at `/dev/login` is a small container in the test overlay, routed only there. The web image is identical in every mode and contains no switch.
- **Parity between modes** means the same claim names, the same scopes and client kind, and a `sub` and `email` that resolve to the same persona. Memberships reference a persona id that both the test issuer and Kratos map to.
- **Guards.** Deployed configuration contains no test issuer; a policy check on rendered config and `aperture admin doctor` both fail if one appears.
- **Cross-site requests.** The API accepts session cookies, so every state-changing request needs a JSON content type and a custom header, with `SameSite=Lax` cookies.
- **Services.** Each worker and `mcp-server` has its own client-credentials identity. Calls carry `acting_for` (identity and workspace) and `core-api` re-checks that person's membership at call time. `mcp-server` validates tokens issued for itself and never forwards them.
- **The collector** is not behind Oathkeeper. Beacons carry a public site key; log uploads are signed with a per-site key pair.

## Alternatives considered

- **A gateway we write.** Rejected by ADR 0000.
- **An auth-mode switch inside services or the web app.** Rejected: a switch that exists can ship switched on.
- **Keycloak for people and machines.** Covers the device flow and client registration and releases often. Not chosen: it replaces Kratos and Hydra but not Oathkeeper or Keto, and gives up Ory Elements. Revisit if the Hydra check for MCP fails.

## Consequences

- Open-source Ory releases about twice a year. ADR 0000 records it as a named exception to the adoption bar.
- Several claims here rest on behavior not yet checked against the current releases. They are listed under *Verify first* in `docs/architecture.html` and are settled by spikes before spec 002 is implemented.
- The web app learns who the caller is from `GET /api/v1/me`, never from Kratos directly, so it behaves the same in both modes.
