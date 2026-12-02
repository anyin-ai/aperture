export async function register(): Promise<void> {
  if (process.env["NEXT_RUNTIME"] !== "nodejs") {
    return;
  }
  const { loadWebConfig } = await import("./config.ts");
  try {
    const { config } = loadWebConfig(process.env);
    if (config.log.level !== "error" && config.log.level !== "warn") {
      console.info(`web: configuration loaded (log.level=${config.log.level})`);
    }
  } catch (error) {
    console.error(`web: ${error instanceof Error ? error.message : String(error)}`);
    process.exit(2);
  }
}
