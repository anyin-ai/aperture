import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

const GOOD_TEST = "tests/acceptance/001-good/ac-1-greeting-prints-hello.spec.ts";

test("@AC-26 an edited superseded test is refused", async () => {
  const repo = await given(
    'the fixture spec "superseder", which lists "good @AC-1" under "Supersedes"',
    () => {
      const created = checkout(["001-good", "011-superseder"]);
      expect(created.read("specs/011-superseder/spec.md")).toContain("good @AC-1");
      return created;
    },
  );

  await and('the earlier test for "good @AC-1" has been edited', () => {
    repo.commit(
      "test: edit the earlier greeting test",
      {},
      {
        [GOOD_TEST]: repo.read(GOOD_TEST).replace('toBe("hello")', 'toContain("hello")'),
      },
    );
  });

  const result = await when('the developer runs "aperture dev spec check superseder"', () =>
    repo.aperture("dev", "spec", "check", "superseder"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output says a superseded test is replaced, not edited", () => {
    expect(result.output).toContain("a superseded test is replaced, not edited");
  });
});
