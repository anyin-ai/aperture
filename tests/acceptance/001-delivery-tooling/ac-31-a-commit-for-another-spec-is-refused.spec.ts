import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, TRAILERS } from "./checkout.ts";

test("@AC-31 a commit for another spec is refused", async () => {
  const repo = checkout(["001-good"]);
  const other = await given(
    'a branch for the spec "good" where one commit carries "Spec: other"',
    () => {
      repo.branch("impl/001-good");
      repo.commit(
        "feat: greet by name",
        { Spec: "001", Role: "implementer", ...TRAILERS },
        { "services/greeter/src/domain/greeting.rs": "pub fn greeting() {}\n" },
      );
      repo.commit(
        "feat: greet in French",
        { Spec: "001", Role: "implementer", ...TRAILERS },
        { "services/greeter/src/domain/french.rs": "pub fn bonjour() {}\n" },
      );
      return repo.commit(
        "feat: greet in German",
        { Spec: "other", Role: "implementer", ...TRAILERS },
        { "services/greeter/src/domain/german.rs": "pub fn hallo() {}\n" },
      );
    },
  );

  const result = await when('the developer runs "aperture dev role check"', () =>
    repo.aperture("dev", "role", "check"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the commit and both specs", () => {
    const line = result.output.split("\n").find((text) => text.includes(other.short)) ?? "";
    expect(line, result.output).toContain('"other"');
    expect(line).toContain('"001"');
  });
});
