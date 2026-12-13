import fs from "node:fs";
import path from "node:path";
import process from "node:process";

function deepestExpectError(step) {
  let found = null;
  for (const child of step.steps ?? []) {
    const deeper = deepestExpectError(child);
    if (deeper) {
      found = deeper;
    } else if (child.category === "expect" && child.error) {
      found = {
        title: child.title ?? "",
        message: child.error.message ?? "",
      };
    }
  }
  return found;
}

export default class RedReporter {
  constructor() {
    this.rootDir = process.cwd();
    this.errors = [];
    this.specs = [];
  }

  onBegin(config) {
    if (config?.rootDir) {
      this.rootDir = config.rootDir;
    }
  }

  onError(error) {
    this.errors.push({ message: error?.message ?? String(error) });
  }

  onTestEnd(test, result) {
    const file = path.relative(this.rootDir, test.location.file).split(path.sep).join("/");
    const steps = (result.steps ?? []).map((step) => ({
      title: step.title ?? "",
      error: step.error ? { message: step.error.message ?? "" } : null,
      expectStep: step.error ? deepestExpectError(step) : null,
    }));
    const errors = (result.errors ?? []).map((error) => ({
      message: error?.message ?? "",
    }));
    this.specs.push({
      file,
      title: test.title,
      tests: [{ results: [{ status: result.status, errors, steps }] }],
    });
  }

  onEnd() {
    const output = process.env.APERTURE_RED_REPORT;
    if (!output) {
      return;
    }
    const payload = {
      errors: this.errors,
      suites: [{ specs: this.specs }],
    };
    fs.writeFileSync(output, JSON.stringify(payload));
  }
}
