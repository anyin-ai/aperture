import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, TRAILERS } from "./checkout.ts";

test("@AC-15 a commit without a role is refused", async () => {
  const repo = checkout(["001-good"]);
  const commit = await given('a branch where one commit has no "Role" trailer', () => {
    repo.branch("impl/001-good");
    return repo.commit(
      "feat: greet by name",
      { Spec: "001", ...TRAILERS },
      { "services/greeter/src/domain/greeting.rs": "pub fn greeting() {}\n" },
    );
  });

  const result = await when('the developer runs "aperture dev role check"', () =>
    repo.aperture("dev", "role", "check"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the commit", () => {
    expect(result.output).toContain(`commit ${commit.short}`);
    expect(result.output).toContain("no Role trailer");
  });
});
