import assert from "node:assert/strict";
import console from "node:console";
import { stdout } from "node:process";
import { isDeepStrictEqual, promisify } from "node:util";

export default class Observations {
  records = new Map();
  failures = [];
  position = 0;

  printsToStdio() {
    return true;
  }
  version() {
    return "v2";
  }

  onBegin(suite) {
    this.total = suite.allTests().length;
  }

  onError(error) {
    this.failures.push(error.message);
  }

  onTestBegin(test, result) {
    const project = test.parent.project().name;
    this.records.set(result, {
      id: test.id,
      title: test.title,
      location: test.location,
      project,
      steps: [],
      order: [],
    });
  }

  onStepBegin(test, result, step) {
    const { steps, order } = this.records.get(result);
    const { category, title, location } = step;
    steps.push({
      category,
      title,
      location,
      expected: step.params?.expected,
      start: this.position++,
      parent: order.indexOf(step.parent),
    });
    order.push(step);
  }

  onStepEnd(test, result, step) {
    const { steps, order } = this.records.get(result);
    const entry = steps[order.indexOf(step)];
    entry.end = this.position++;
    entry.error = step.error;
    entry.skipped = step.annotations?.some((a) => a.type === "skip");
  }

  onTestEnd(test, result) {
    const entry = this.records.get(result);
    delete entry.order;
    const { errors, retry, status, startTime, duration } = result;
    const traces = result.attachments.filter((a) => a.name === "trace").map((a) => a.path);
    Object.assign(entry, {
      errors,
      retry,
      status,
      startTime,
      duration,
      traces,
      expected: test.expectedStatus,
    });
  }

  async onEnd({ status }) {
    const records = [...this.records.values()];
    const report = JSON.stringify({ status, total: this.total, failures: this.failures, records });
    await promisify(stdout.write).call(stdout, `${report}\n`);
  }
}

export function proof({ steps, errors }) {
  const actions = steps.filter((s) => s.category === "test.step");
  const first = actions.find((s) => /^(Given|When|Then|And) new:\s*\S/.test(s.title));
  const failed = steps.filter((s) => s.error).sort((a, b) => a.end - b.end);
  const [failure] = failed;
  assert(
    steps.every((s) => s.end >= s.start && !s.skipped),
    "incomplete or skipped step",
  );
  assert(first !== failure || !first, "no assertion in first new step");
  assert(
    first && failure?.start > first.start,
    failure?.category === "expect" ? "earlier step" : "setup failure",
  );
  assert(
    actions.every((s) => /^(Given|When|Then|And) \S/.test(s.title)),
    "invalid step",
  );
  const prior = actions.slice(0, actions.indexOf(first) + 1);
  assert(
    prior[0].title.startsWith("Given ") &&
      prior.filter((s) => s.title.startsWith("When ")).length === 1,
    "missing Given or When",
  );
  for (const [i, s] of prior.entries()) {
    assert(!i || prior[i - 1].end < s.start, "overlapping steps");
    if (s.title.startsWith("Then "))
      assert(
        prior.slice(0, i).some((a) => a.title.startsWith("When ")),
        "Then before When",
      );
  }
  assert(
    failure.category === "expect" && failure.end < first.end,
    "no assertion in first new step",
  );
  let parent = steps[failure.parent];
  while (parent && parent !== first && parent.start < failure.start) parent = steps[parent.parent];
  assert(parent === first, "no assertion inside first new step");
  assert(
    steps.every((s) => s.start >= first.start || s.end < first.start),
    "incomplete earlier step",
  );
  const { message, location } = failure.error;
  assert(
    location && message && isDeepStrictEqual(location, failure.location),
    "wrong assertion location",
  );
  assert(
    errors[0]?.message === message && isDeepStrictEqual(errors[0].location, location),
    "wrong first error",
  );
  for (const s of failed)
    assert(["test.step", "expect"].includes(s.category), "setup or teardown error");
  for (const e of errors)
    assert(
      failed.some(
        (s) =>
          s.category === "expect" &&
          s.error.message === e.message &&
          isDeepStrictEqual(e.location, s.location),
      ),
      "non-assertion error",
    );
  for (const step of steps.filter(
    (s) => s.start < first.start && ["test.step", "expect"].includes(s.category),
  ))
    console.log("passed", step.title, step.expected ?? "");
  console.log("failed", first.title, message);
}
