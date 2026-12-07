import { defineSchema, loadConfig, type ResolvedConfig } from "@aperture/platform/config";
import { z } from "zod";

export const CONFIG_FILE = "/etc/aperture/web.yaml";

export const schema = defineSchema({
  keys: [{ name: "log.level" }, { name: "edge.url" }],
  defaults: { "log.level": "info", "edge.url": "http://traefik" },
  shape: z.object({
    log: z.object({ level: z.enum(["error", "warn", "info", "debug"]) }),
    edge: z.object({ url: z.url() }),
  }),
});

export type WebConfig = z.infer<typeof schema.shape>;

export function loadWebConfig(env: Record<string, string | undefined>): ResolvedConfig<WebConfig> {
  return loadConfig(schema, { env, file: CONFIG_FILE });
}
