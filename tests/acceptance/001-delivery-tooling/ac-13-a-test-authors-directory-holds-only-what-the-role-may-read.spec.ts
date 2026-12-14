import { existsSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { and, given, run, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-13 a test author's directory holds only what the role may read", async () => {
  const repo = await given('the checkout contains "services/", "apps/" and "specs/"', () => {
    const created = checkout(["001-good"]);
    for (const dir of ["services", "apps", "specs"]) {
      expect(created.exists(dir), dir).toBe(true);
    }
    return created;
  });

  const result = await when('the developer runs "aperture dev role start test-author good"', () =>
    repo.aperture("dev", "role", "start", "test-author", "good"),
  );

  const directory = /^Directory: (.+)$/m.exec(result.stdout)?.[1]?.trim() ?? "";
  await then('a new directory exists that contains "specs/" and "tests/acceptance/"', () => {
    expect(directory, result.output).not.toBe("");
    expect(existsSync(directory)).toBe(true);
    expect(existsSync(join(directory, "specs/001-good/spec.md"))).toBe(true);
    expect(existsSync(join(directory, "tests/acceptance"))).toBe(true);
  });

  await and('it contains no "services/", no "apps/" and no git history of them', () => {
    expect(existsSync(join(directory, "services"))).toBe(false);
    expect(existsSync(join(directory, "apps"))).toBe(false);
    const history = run("git", ["log", "--all", "--name-only", "--format="], { cwd: directory });
    expect(history.status, history.output).toBe(0);
    expect(history.stdout).not.toMatch(/^(services|apps)\//m);
  });

  await and("the output prints the line to start an agent with", () => {
    expect(result.stdout).toContain(
      "You are the `test-author` for spec `001`. Read `AGENTS.md` and `docs/agents/test-author.md`",
    );
  });
});
