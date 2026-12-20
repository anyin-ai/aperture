# Glossary

The only source of domain words. Specs, tests, API names, events and UI copy use these words and no synonyms.

Humans own this file. A spec that needs a new word adds it here in the same change, and the human approves the word together with the scenarios.

| Word | Means | Do not say |
|------|-------|------------|
| Organization | The account that owns one or more workspaces | tenant, company, account |
| Workspace | The unit of data and permissions. One piece of work lives here. | project, team |
| Membership | A person's or an API key's role in one workspace | user role, assignment |
| API key | A credential for a machine caller in one workspace. It holds a membership with one role, and revoking it deletes that membership. | service account, access key |
| Organization membership | A person's role in one organization: `owner` or `admin` | org user |
| Invitation | An offer of a role in one workspace, addressed to an email. The person joins only by accepting it. | invite link, add member |
| Persona | A seeded person used in scenarios and in `aperture dev login --as`: `owner@acme`, `admin@acme`, `analyst@acme`, `viewer@acme`, `agency@orbit`, `analyst@globex`, `guest` | test user |
| Role | `owner`, `admin`, `member` or `viewer`, stored on the membership and returned by `GET /api/v1/me` | permission level |
| Developer | A person working in a checkout of this repository. The actor in scenarios about `aperture dev`. | operator, user |
| Visitor | A person who is not signed in | anonymous user, guest |
| Internal token | The token the edge signs for `core-api` after proving who is calling: identity only, audience `core-api`, valid for 60 seconds | gateway token, session token |
| Edge key set | The keys the edge signs internal tokens with. `aperture dev up` generates it per checkout; a key is rotated by adding one. | JWT secret, signing secret |
| Test issuer | The container that proves identity in test mode in place of Kratos, signing with its own key set. `core-api` never accepts its tokens directly. | mock login, fake auth |
| Brand | A name and domain whose AI visibility Aperture measures | client, account |
| Alias | Another name supplied for the same brand | |
| Competitor | Another brand tracked for comparison | rival |
| Surface | One AI system we probe: a provider, a model and a mode | engine, channel |
| Prompt | A question we send to a surface, in one locale | query, keyword |
| Probe | One prompt sent to one surface | LLM request, LLM call |
| Mention | An occurrence of the brand name or an alias in the answer text outside links and citation markers | |
| Citation | A source the surface explicitly attributes to a position in the answer | |
| Consulted URL | A URL the surface reports using during search, whether or not the answer cites it | |
| Probe run | A set of probes started together | probe job, probe batch |
| Site | A customer domain we collect traffic and crawl data for | property |
| Scenario | One example of behavior: one persona, one action, one observable outcome, tagged `@AC-n` | requirement, story |
| Acceptance criterion | The scenario's `@AC-n` tag. The criterion is the scenario. | ticket |
| Web app | The main product interface, `apps/web` (Next.js). Admin and ops screens live here, behind roles. | console, dashboard, frontend, portal |
| Workbench | The development control panel, `apps/workbench` (Angular): the visual companion of `aperture dev`. Not shipped to customers. | admin app, dev console, devtools |

"Do not say" bans a word for the meaning in its row only. "User" for a persona is banned; an OAuth client, a crawl job and an HTTP request keep their technical names.

Scenario tags:

- `@persona-<name>` names the persona who acts, by the part before the `@`, with the organization added where two share it (`@persona-analyst-globex`). `@persona-developer` and `@persona-visitor` name the two actors who are not personas. `@persona-each` marks a Scenario Outline whose rows each name their own persona.
- `@mode-test` and `@mode-ory` limit a scenario to one way of signing in. A scenario without either runs in both.
- `@changes-seed` marks a scenario that changes seeded data, so the seed is reset after it.

Two technical names stay technical, and the glossary says so:

- `workspace_id` is the column on every workspace-owned row. "Tenant" is the database word for that column. "Workspace" is the product word.
- An identity is the person in Kratos, or from M1 an API key. A persona is an identity plus its memberships.
