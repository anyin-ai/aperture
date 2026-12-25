import { throws } from "node:assert/strict";
import { test } from "node:test";
import { proof } from "./reporter.mjs";

function observation() {
  const location = { file: "export.spec.ts", line: 12, column: 8 };
  const error = { location, message: "expected a file" };
  const steps = ["Given an export", "When I save", "Then new: the file exists"].map((title, i) => ({
    category: "test.step",
    title,
    start: i * 10,
    end: i * 10 + 9,
  }));
  steps.push(
    { category: "test.step", title: "And the folder is visible", parent: 2, start: 21, end: 28 },
    { category: "expect", title: "Check download", parent: 3, start: 22, end: 23, location, error },
  );
  return { steps, errors: [error] };
}

test("RED follows nested assertions under the first new observation only", () => {
  const { steps, errors } = observation();
  steps[1].title = "When I search for Then new: text";
  steps[2].title = "Then new:   a file exists";
  steps.push({ category: "test.step", title: "When I close the dialog", start: 30, end: 31 });
  proof({ steps, errors });
  steps[4].parent = 1;
  throws(() => proof({ steps, errors }), /no assertion inside/);
});

test("a RED marker must name an observation after the initial Given and single When", () => {
  for (const [index, title, reason] of [
    [0, "And an export", /missing Given/],
    [0, "Setup Given an export", /invalid step/],
    [1, "And I save", /missing Given or When/],
    [2, "When new: I save again", /missing Given or When/],
    [2, "Then new:  ", /earlier step/],
    [2, "Then I explain Then new: export", /earlier step/],
  ]) {
    const data = observation();
    data.steps[index].title = title;
    throws(() => proof(data), reason, title);
  }
});

test("RED rejects an unreported, unrelated or misattributed assertion error", () => {
  const data = observation();
  const assertion = data.steps.at(-1);
  const { message, location } = assertion.error;
  for (const errors of [
    [],
    [{ message: "other", location }],
    [{ message, location: { ...location, line: 10 } }],
  ]) {
    throws(() => proof({ ...data, errors }), /wrong first error/);
  }
  for (const extra of [
    { message: "other", location },
    { message, location: { ...location, line: 10 } },
  ]) {
    throws(() => proof({ ...data, errors: [assertion.error, extra] }), /non-assertion error/);
  }
  assertion.error = { message: "", location };
  throws(() => proof(data), /wrong assertion location/);
  delete assertion.error;
  throws(() => proof(data), /setup failure/);
});
