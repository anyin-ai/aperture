import fs from "node:fs";
import path from "node:path";
import process from "node:process";

function deepestExpect(step) {
  let deepest = step;
  for (const child of step.steps ?? []) {
    if (child.category === "expect" && child.error) {
      deepest = deepestExpect(child);
    }
  }
  return deepest;
}

function collectExpectErrors(step, out) {
  for (const child of step.steps ?? []) {
    if (child.category === "expect" && child.error) {
      const inner = deepestExpect(child);
      out.push({
        title: child.title ?? "",
        message: child.error.message ?? "",
        stack: child.error.stack ?? "",
        innerTitle: inner.title ?? "",
        innerMessage: inner.error?.message ?? child.error.message ?? "",
      });
    } else {
      collectExpectErrors(child, out);
    }
  }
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
    const steps = (result.steps ?? []).map((step) => {
      const expectSteps = [];
      collectExpectErrors(step, expectSteps);
      return {
        title: step.title ?? "",
        error: step.error
          ? {
              message: step.error.message ?? "",
              stack: step.error.stack ?? "",
            }
          : null,
        expectSteps,
      };
    });
    const errors = (result.errors ?? []).map((error) => ({
      message: error?.message ?? "",
      stack: error?.stack ?? "",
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
