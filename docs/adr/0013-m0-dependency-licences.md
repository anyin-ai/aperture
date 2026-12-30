# 0013. M0 dependency licence decisions

Status: proposed

## Context

The dependency check on [PR #25](https://github.com/anyin-ai/aperture/pull/25) flags three packages under [ADR 0008](./0008-infrastructure-licences.md). The [decision records](../../quality/licence-decisions.yaml) identify the exact versions, SPDX expressions, lockfiles and integrity digests for review.

## Proposal

Limit each decision to its recorded use. Inspection of the Linux `amd64` and `arm64` application images built from [fddadfe](https://github.com/anyin-ai/aperture/commit/fddadfede9308a487fac3a5d8644e12a1bca3901) showed the following.

- Both web images contained `caniuse-lite` data and seven JavaScript files under `dist/unpacker`. Allow that unmodified package in `apps/web` only with upstream attribution and notices retained.
- Neither web application tree contained `@img/sharp-wasm32`. Allow it in the lockfile only while the optional fallback remains excluded from shipped code, images and client bundles.
- Neither `services/core-api` runtime archive contained a `dataflow-nullaway` JAR. Allow it only as a build-time dependency of the NullAway compiler plugin.

A missing path alone cannot establish that a bundle excludes the code. Require evidence for each packaging condition. A change to a version, digest, licence expression, upstream content or packaging requires a new review.

## Consequences

The general allow-list stays unchanged. These proposed records have no effect on automated checks. A separate change must verify the conditions and reject missing or ambiguous evidence before applying a decision.
