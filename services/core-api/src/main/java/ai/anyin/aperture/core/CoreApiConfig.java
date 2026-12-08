package ai.anyin.aperture.core;

import ai.anyin.aperture.platform.config.ConfigKey;
import ai.anyin.aperture.platform.config.ConfigSchema;
import ai.anyin.aperture.platform.config.ResolvedConfig;
import java.util.List;
import java.util.Map;

final class CoreApiConfig {
  static final ConfigSchema SCHEMA =
      new ConfigSchema(
          List.of(ConfigKey.secret("database.url"), ConfigKey.plain("log.level")),
          Map.of("log.level", "info"));

  private CoreApiConfig() {}

  static Map<String, Object> springProperties(ResolvedConfig config) {
    return Map.of(
        "spring.datasource.url", config.get("database.url"),
        "logging.level.root", config.get("log.level"));
  }
}
