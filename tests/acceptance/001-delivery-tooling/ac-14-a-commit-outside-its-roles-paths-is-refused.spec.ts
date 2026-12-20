import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, TRAILERS } from "./checkout.ts";

const GOOD_TEST = "tests/acceptance/001-good/ac-1-greeting-prints-hello.spec.ts";

test("@AC-14 a commit outside its role's paths is refused", async () => {
  const repo = checkout(["001-good"]);
  const commit = await given(
    'a branch where a commit with "Role: implementer" changes a file in "tests/acceptance/"',
    () => {
      repo.branch("impl/001-good");
      return repo.commit(
        "fix: loosen the greeting test",
        { Spec: "001", Role: "implementer", ...TRAILERS },
        { [GOOD_TEST]: `${repo.read(GOOD_TEST)}\n` },
      );
    },
  );

  const result = await when('the developer runs "aperture dev role check"', () =>
    repo.aperture("dev", "role", "check"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the commit, the role and the path", () => {
    expect(result.output).toMatch(
      new RegExp(`commit ${commit.short} by the implementer changes ${GOOD_TEST}`),
    );
  });
});
