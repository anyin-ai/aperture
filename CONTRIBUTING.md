# Contributing to Aperture

Thank you for your interest in contributing! Aperture is open source and welcomes contributions of all kinds.

## How to Contribute

### Reporting Bugs

Please open a GitHub issue with:
- A clear description of the problem
- Steps to reproduce
- Expected vs actual behavior
- Your environment (OS, Docker version, browser)

### Suggesting Features

Open a GitHub issue with the `enhancement` label. Describe:
- The use case you're trying to solve
- Your proposed solution
- Any alternatives you've considered

### Submitting Pull Requests

1. Fork the repository
2. Create a feature branch: `git checkout -b feature/your-feature-name`
3. Make your changes following the guidelines below
4. Run tests: `cd backend && pytest tests/ -v`
5. Build the frontend: `cd frontend && pnpm run build`
6. Open a pull request with a clear description of your changes

## Development Setup

See [DOCS.md](DOCS.md) for full setup instructions.

## Core Principle: Adopt, Don't Build

Don't reinvent the wheel. Before writing code for a concern that is not Aperture's product domain (UI components, CLI parsing, terminal output, auth, crypto, retries, scheduling, codegen and so on), use a maintained library, service or open specification. A dependency qualifies when it has a release in the last six months, more than one maintainer or a backing organisation, and a licence compatible with self-hosted distribution. If no candidate qualifies, record the decision in an ADR under `docs/adr/` before building it yourself.

## Core Principle: Behavior by Example (BDD)

Behaviour is specified as concrete examples before tests or code exist. Each acceptance criterion is a Gherkin scenario in the spec: one persona, one action, and an outcome someone can observe, written in the words of `docs/glossary.md`. The human approves those examples. Each scenario then becomes one ordinary acceptance test, with no step-definition framework in between. Combinatorial rules stay tables, and mathematical rules stay property tests. See [AGENTS.md](AGENTS.md).

## Core Principle: Nobody Grades Their Own Work

Every feature goes spec → acceptance tests → implementation → independent verification. The person or agent session who implements a change never writes its acceptance tests and never verifies it. Acceptance tests are written from the approved spec, shown to fail first, and locked before implementation. Verification runs from a clean checkout against a clean stack and records evidence for each acceptance criterion. Reviewers judge the outcome first: the PR leads with what a user can now do and the evidence for each criterion. It also lists any changes the spec did not ask for, any changed expectations, anything not verified, and the files whose code needs reading. See [AGENTS.md](AGENTS.md) for the roles and gates.

## Core Principle: Evidence, Not Gut Feeling

A change is verified when its checks say so, not when someone feels confident about it. Every layer, from linting and migrations to contracts, acceptance tests and mutation testing, produces a machine-readable report, and `aperture dev verify --json` turns them into one scorecard judged against `quality/thresholds.yaml`. If an important property of the system can only be checked by reading the code, add a check for it. See [AGENTS.md](AGENTS.md) for the layers and the report formats.

## Code Style

### Backend (Python)

- Follow PEP 8
- Use type hints throughout
- Write docstrings for public functions
- Keep functions small and focused
- Add tests for new functionality in `backend/tests/`

### Frontend (TypeScript/React)

- Use TypeScript strict mode
- Functional components with hooks (no class components)
- Keep components focused — split large components
- Use Tailwind CSS for styling
- No inline styles

## Adding a New LLM Provider

1. Create `backend/app/services/llm/<provider>_service.py`
2. Implement an async function returning `LLMResponse` (reuse `post_with_retries`, `extract_chat_content`, and the reproducibility constants from `app.services.llm`)
3. Add the provider + its models to the catalog in `backend/app/services/llm/providers.py` — this is the single source of truth; the `/api/providers` endpoint, audit-create validation, and the frontend dropdown all derive from it
4. Wire the provider into `audit_service.py`'s `_call_provider` function
5. Add the provider's API-key field to the frontend Settings UI (`frontend/src/views/Settings.tsx`); the model dropdown in `views/Audits.tsx` updates automatically from `/api/providers`
6. Add tests (mock the HTTP with `httpx.MockTransport` — no real network calls)

## Commit Messages

Use conventional commits:
- `feat:` — new feature
- `fix:` — bug fix
- `docs:` — documentation changes
- `test:` — adding or fixing tests
- `refactor:` — code refactoring
- `chore:` — maintenance tasks

## License

By contributing, you agree that your contributions will be licensed under the MIT License.
