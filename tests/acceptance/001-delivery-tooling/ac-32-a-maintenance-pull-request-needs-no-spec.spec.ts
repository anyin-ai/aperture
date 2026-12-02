import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-32 a maintenance pull request needs no spec", async () => {
  const repo = checkout(["001-good"]);
  await given(
    'a branch that changes only "README.md", with commits that carry "Role: maintainer" and no "Spec"',
    () => {
      repo.branch("chore/readme");
      repo.commit("docs: add a readme", { Role: "maintainer" }, { "README.md": "# Fixture\n" });
      repo.commit(
        "docs: say what the fixture is",
        { Role: "maintainer" },
        { "README.md": "# Fixture\n\nA checkout for the delivery tools.\n" },
      );
    },
  );

  const result = await when('the developer runs "aperture dev role check"', () =>
    repo.aperture("dev", "role", "check"),
  );

  await then("the command exits with status 0", () => {
    expect(result.status, result.output).toBe(0);
  });

  await and('the output shows the kind "maintenance"', () => {
    expect(result.output).toMatch(/^kind: maintenance$/m);
  });
});
