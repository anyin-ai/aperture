# AGENTS.md — Context for AI Assistants

**Aperture** is open-source AI visibility infrastructure: it tracks how brands appear (or don’t) across ChatGPT, Perplexity, and other LLM-powered search engines. Self-hosted, bring your own API keys.

## Core Principle: Adopt, Don't Build

Don't reinvent the wheel. Any concern that is not Aperture's product differentiator uses a maintained library, service or open specification; our code is the domain logic plus thin glue.

- **Build:** visibility analysis (mentions, citations, scoring), the action layer and domain model, ingestion and classification rules, agent and content workflows, CLI command tree, MCP tool mapping, product screens.
- **Adopt:** everything else — UI components (e.g. shadcn/ui, assistant-ui, Ory Elements), CLI parsing and terminal output (e.g. clap and its ecosystem in Rust), auth, crypto, transport, storage, retries, schedulers, outboxes, codegen, migrations, release tooling.
- **Adoption bar:** a release in the last six months, more than one maintainer or a backing organisation, a licence compatible with shipping Aperture self-hosted, works in our language and build.
- **Exceptions:** hand-writing something on the "adopt" side needs an ADR in `docs/adr/` naming the candidates considered and why each failed the bar.

## Stack

| Layer   | Tech |
|--------|------|
| Backend | Python 3.12, FastAPI, SQLAlchemy, Pydantic |
| Frontend | TypeScript, React, Next.js (App Router), Tailwind CSS |
| Run     | Docker Compose (optional); can run backend/frontend locally |

## Where to Look

- **API & app entry:** `backend/app/main.py`
- **DB models & schemas:** `backend/app/models.py`, `backend/app/schemas.py`
- **API routes:** `backend/app/routers/` (brands, queries, audits, results, settings)
- **Business logic:** `backend/app/services/` — `audit_service.py`, `analysis.py`, `services/llm/*.py` for each provider
- **Tests:** `backend/tests/` (pytest)
- **Frontend:** `frontend/src/` — `app/` (Next.js App Router routes + layout + `/api` proxy), `views/` (page components), `components/`, `hooks/`, `api/`, `types/`

## Run & Test

- **Full stack:** `docker compose up -d` → UI http://localhost:3000, API http://localhost:8000
- **Backend dev:** `cd backend && pip install -r requirements.txt && uvicorn app.main:app --reload`
- **Frontend dev:** `cd frontend && pnpm install && pnpm run dev`
- **Backend tests:** `cd backend && pytest tests/ -v`
- **Frontend build:** `cd frontend && pnpm run build`

## Conventions

See [CONTRIBUTING.md](CONTRIBUTING.md) for code style (PEP 8, type hints, docstrings; TS strict, functional components, Tailwind). See [DOCS.md](DOCS.md) for architecture and configuration.
