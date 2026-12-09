## 1. Outcome

What a user can do now, and for which personas.

## 2. Evidence per scenario

For each `@AC-n`: the Then line, then the video, screenshots, command output or journal entries that show it. Before and after for UI changes.

## 3. Try it

The commands that reach the feature as a persona.

## 4. Unrequested changes

Diff hunks that map to no scenario.

## 5. Changed expectations

Snapshots, contracts, migrations, thresholds.

## 6. Not verified

What did not run. Say "none" if everything ran.

## 7. Where to read code

Files the risk rules in `quality/review-rules.yaml` flag, with the reason.

## 8. Scorecard and provenance

Commit, environment, run IDs. `aperture dev verify spec <spec> --packet` renders sections 1 to 8 from `verification.json` and `verification.md`.
