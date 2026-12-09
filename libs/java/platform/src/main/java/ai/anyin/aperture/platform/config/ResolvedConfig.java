package ai.anyin.aperture.platform.config;

import java.util.Map;

public record ResolvedConfig(Map<String, String> values) {
  public ResolvedConfig {
    values = Map.copyOf(values);
  }

  public String get(String key) {
    String value = values.get(key);
    if (value == null) {
      throw new ConfigException("unknown configuration key " + key);
    }
    return value;
  }
}
