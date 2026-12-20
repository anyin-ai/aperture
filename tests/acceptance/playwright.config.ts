import { defineConfig, devices } from "@playwright/test";
import { REPOSITORY } from "./_harness/cli.ts";
import { projects } from "./_harness/suite.ts";

export default defineConfig({
  testDir: ".",
  testMatch: "*/**/*.spec.ts",
  testIgnore: "**/fixtures/**",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  forbidOnly: true,
  timeout: 20 * 60 * 1000,
  expect: { timeout: 15_000 },
  reporter: [["list"], ["junit", { outputFile: "../../reports/acceptance/junit.xml" }]],
  outputDir: "../../test-results/acceptance",
  use: {
    ...devices["Desktop Chrome"],
    trace: "retain-on-failure",
    video: "retain-on-failure",
  },
  projects: projects(REPOSITORY, process.env["ACCEPTANCE_SPEC"]),
});
