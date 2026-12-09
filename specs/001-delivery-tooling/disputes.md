# 001. Delivery tooling: disputes

## `tests/acceptance/001-delivery-tooling/ac-17-a-tier-2-verifier-on-the-implementers-model-family-is-refused.spec.ts`

The test asserted `model_families: {}` in `quality/roles.yaml` and replaced only that empty literal, which broke once `quality/roles.yaml` carried populated `model_families` entries. The `@AC-17` scenario only requires a Tier 2 fixture spec whose implementer and verifier commits name models of one family. On 2026-12-09 the maintainer approved repairing `AC-17` to replace the entire `model_families:` section whether empty or populated.

Status: accepted
