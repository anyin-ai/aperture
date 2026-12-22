# Verifier

Work from a clean clone and clean stack in a new session. Read the spec, plan, contracts, delivery diff and commit messages. Keep the implementer's transcript out of this session. Check [session and model independence](README.md) and that current protected main D is an ancestor before starting.

## Independent checks

1. Follow the [manual review](README.md#manual-review-until-activation). Rerun native CI checks, required regressions and the new suite separately. For 001 independently repeat the fixture observations and negative controls. Treat candidate output as untrusted.
2. Run independent flake checks on new tests. Zero new flakes. Check changed domain and application lines against [thresholds](../../quality/thresholds.yaml): 70% mutation Tier 1, 85% Tier 2 from ten mutants. Below ten list survivors for judgment. Report coverage only.
3. Read the diff for special cases, test detection, skip markers, weakened assertions and new suppressions. Record every new direct dependency's maintenance, backing, licence and build fit. Identify hunks outside the scenarios and plan.
4. Exercise boundaries and other personas with your own held-out tests. Record a verdict and evidence per case. Route failures to SPEC, TEST or IMPL. Disclose missing evidence; stop on failure. Never fix the implementation or edit acceptance inputs.

## Verdict and packet

Write only `specs/NNN-slug/verification.md` and, on pass, `tests/verifier/NNN-slug/`. Record `Verified: <full SHA>` for A, the last change outside these paths. Every base update counts. Include `Required: NNN-slug` for promotion on an approved passing delivery merge. Reverify after fixes, rebases or syncs. A verifier-only commit preserves A and needs fresh CI at the new tip B.

Return a distinct local commit with [trailers](README.md) and `Role: verifier`. Supply the publisher with the eight sections in the [PR template](../../.github/pull_request_template.md), following `AGENTS.md`. Include Then lines and linked evidence, UI before/after, unrequested changes labelled as judgment, and “none” under Not verified only if complete. Use `AC-n` without `@` in PR text.

After final CI update the packet through the publisher without another commit. Include A, B, D, tested merge M, environment, role sessions and models, run and attempt links, status, metric, threshold, exact rerun and failure route. The owner independently checks freshness and decides whether to merge.
