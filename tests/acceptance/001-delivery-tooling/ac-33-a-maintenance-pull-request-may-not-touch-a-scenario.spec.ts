import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-33 a maintenance pull request may not touch a scenario", async () => {
  const repo = checkout(["001-good"]);
  const path = "specs/001-good/spec.md";
  await given(
    'a branch with "Role: maintainer" commits that changes a scenario in a "spec.md"',
    () => {
      repo.branch("chore/wording");
      const original = repo.read(path);
      const changed = original.replace('Then the output says "hello"', 'Then the output says "hi"');
      expect(changed).not.toBe(original);
      repo.commit("docs: friendlier greeting", { Role: "maintainer" }, { [path]: changed });
    },
  );

  const result = await when('the developer runs "aperture dev role check"', () =>
    repo.aperture("dev", "role", "check"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the file and says the change needs a spec pull request", () => {
    expect(result.output).toMatch(/changes specs\/001-good\/spec\.md .*needs a spec pull request/);
  });
});
