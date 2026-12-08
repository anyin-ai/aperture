import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  testMatch: "*/**/*.spec.ts",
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
});
