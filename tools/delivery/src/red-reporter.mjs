import fs from "node:fs";
import path from "node:path";
import process from "node:process";

function stripErrorPrefix(message) {
  return message.replace(/^Error:[ \t]*/, "").trimStart();
}

function causalTitles(step, outerMessage, out) {
  const outerBody = stripErrorPrefix(outerMessage);
  for (const child of step.steps ?? []) {
    if (child.category === "expect" && child.error) {
      const childBody = stripErrorPrefix(child.error.message ?? "");
      if (childBody && outerBody.includes(childBody)) {
        if (child.title) {
          out.push(child.title);
        }
        causalTitles(child, outerMessage, out);
      }
    } else {
      causalTitles(child, outerMessage, out);
    }
  }
}

function collectExpectErrors(step, out) {
  for (const child of step.steps ?? []) {
    if (child.category === "expect" && child.error) {
      const message = child.error.message ?? "";
      const titles = [];
      if (child.title) {
        titles.push(child.title);
      }
      causalTitles(child, message, titles);
      out.push({
        title: child.title ?? "",
        titles,
        message,
        stack: child.error.stack ?? "",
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
