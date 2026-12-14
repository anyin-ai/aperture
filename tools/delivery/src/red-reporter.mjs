import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";

function sha256File(filePath) {
  try {
    return crypto.createHash("sha256").update(fs.readFileSync(filePath)).digest("hex");
  } catch {
    return null;
  }
}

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
    this.beginHashes = new Map();
  }

  onBegin(config) {
    if (config?.rootDir) {
      this.rootDir = config.rootDir;
    }
  }

  onError(error) {
    this.errors.push({ message: error?.message ?? String(error) });
  }

  onTestBegin(test) {
    this.beginHashes.set(test.id, sha256File(test.location.file));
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
      line: test.location.line,
      title: test.title,
      fileSha256Begin: this.beginHashes.get(test.id) ?? null,
      fileSha256End: sha256File(test.location.file),
      tests: [{ results: [{ status: result.status, errors, steps }] }],
    });
  }

  onEnd(result) {
    const output = process.env.APERTURE_RED_REPORT;
    if (!output) {
      return;
    }
    const payload = {
      status: result?.status ?? null,
      errors: this.errors,
      suites: [{ specs: this.specs }],
    };
    fs.writeFileSync(output, JSON.stringify(payload));
  }
}
