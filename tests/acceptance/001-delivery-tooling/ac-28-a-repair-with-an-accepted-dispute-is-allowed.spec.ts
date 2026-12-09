import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, parsed } from "./checkout.ts";

test("@AC-28 a repair with an accepted dispute is allowed", async () => {
  const file = "tests/acceptance/014-repaired/ac-1-greeting-prints-hello.spec.ts";
  const repo = await given('the fixture spec "repaired", where one locked test changed', () => {
    const created = checkout(["014-repaired"]);
    const lock = parsed(created.read("specs/014-repaired/acceptance.lock")) as {
      tests: { file: string; sha256: string }[];
    };
    const hash = createHash("sha256")
      .update(readFileSync(created.path(file)))
      .digest("hex");
    expect(lock.tests.find((entry) => entry.file === file)?.sha256).not.toBe(hash);
    return created;
  });

  await and('"disputes.md" has an entry for that test marked accepted', () => {
    const disputes = repo.read("specs/014-repaired/disputes.md");
    expect(disputes).toContain(file);
    expect(disputes).toContain("Status: accepted");
  });

  const result = await when('the developer runs "aperture dev spec check repaired"', () =>
    repo.aperture("dev", "spec", "check", "repaired"),
  );

  await then("the command exits with status 0", () => {
    expect(result.status, result.output).toBe(0);
  });
});
