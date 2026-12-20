import { rmSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, parsed } from "./checkout.ts";

const CHECKS = [
  "spec-check",
  "scenario-trace",
  "acceptance-integrity",
  "red-proof",
  "role-separation",
  "anti-cheat",
  "acceptance",
  "unit",
  "static-analysis",
  "mutation",
];

interface Entry {
  readonly check: string;
  readonly status: string;
  readonly metric: string;
  readonly threshold: string;
  readonly evidence: readonly string[];
  readonly rerun: string;
  readonly route: string;
}

test("@AC-18 the scorecard has one entry per check", async () => {
  const repo = await given('the fixture spec "good" with reports from every check', () => {
    const created = checkout(["001-good"]);
    for (const dir of ["acceptance", "unit", "sarif", "mutation"]) {
      expect(created.exists(`reports/${dir}`), dir).toBe(true);
    }
    rmSync(created.path("specs/001-good/verification.json"), { force: true });
    expect(created.exists("specs/001-good/verification.json")).toBe(false);
    return created;
  });

  const result = await when('the developer runs "aperture dev verify spec good --json"', () =>
    repo.aperture("dev", "verify", "spec", "good", "--json"),
  );

  const path = "specs/001-good/verification.json";
  await then('"verification.json" has one entry per check', () => {
    expect(repo.exists(path), result.output).toBe(true);
    const scorecard = parsed(repo.read(path)) as { entries: Entry[] } | undefined;
    expect(scorecard?.entries.map((entry) => entry.check)).toEqual(CHECKS);
  });

  await and(
    "each entry has a status, a metric, a threshold, evidence, a rerun command and a route",
    () => {
      const scorecard = parsed(repo.read(path)) as { entries: Entry[] } | undefined;
      for (const entry of scorecard?.entries ?? []) {
        expect(["pass", "fail", "skip"], entry.check).toContain(entry.status);
        expect(entry.metric, entry.check).toMatch(/\S/);
        expect(entry.threshold, entry.check).toMatch(/\S/);
        expect(Array.isArray(entry.evidence), entry.check).toBe(true);
        expect(entry.rerun, entry.check).toMatch(/\S/);
        expect(["SPEC", "TEST", "IMPL"], entry.check).toContain(entry.route);
      }
    },
  );
});
