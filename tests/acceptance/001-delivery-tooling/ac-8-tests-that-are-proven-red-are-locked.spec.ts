import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, parsed } from "./checkout.ts";

interface Lock {
  readonly base: string;
  readonly runner: string;
  readonly harness: Readonly<Record<string, string>>;
  readonly tests: readonly { readonly file: string; readonly sha256: string }[];
}

function sha256(path: string): string {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

test("@AC-8 tests that are proven RED are locked", async () => {
  const repo = await given(
    'the fixture spec "red", where every test fails on an assertion at the first step that needs something the spec adds',
    () => checkout(["007-red"]),
  );

  const result = await when('the developer runs "aperture dev spec lock red"', () =>
    repo.aperture("dev", "spec", "lock", "red"),
  );

  await then("the command exits with status 0", () => {
    expect(result.status, result.output).toBe(0);
  });

  const lockPath = "specs/007-red/acceptance.lock";
  await and('"acceptance.lock" lists each test file with its hash', () => {
    expect(repo.exists(lockPath), result.output).toBe(true);
    const lock = parsed(repo.read(lockPath)) as Lock | undefined;
    const files = readdirSync(repo.path("tests/acceptance/007-red")).map(
      (name) => `tests/acceptance/007-red/${name}`,
    );
    expect(lock?.tests.map((entry) => entry.file).sort()).toEqual(files.sort());
    for (const entry of lock?.tests ?? []) {
      expect(entry.sha256).toBe(sha256(repo.path(entry.file)));
    }
  });

  await and("it records the base commit, the harness hash and the test runner version", () => {
    const lock = parsed(repo.read(lockPath)) as Lock | undefined;
    expect(lock?.base).toBe(repo.git("rev-parse", "main"));
    expect(lock?.harness["tests/acceptance/_harness/steps.ts"]).toBe(
      sha256(repo.path("tests/acceptance/_harness/steps.ts")),
    );
    expect(lock?.runner).toMatch(/^@playwright\/test \d+\.\d+\.\d+$/);
  });
});
