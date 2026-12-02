package ai.anyin.aperture.platform.config;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.stream.Stream;

public record ConfigSchema(List<ConfigKey> keys, Map<String, String> defaults) {
  public ConfigSchema {
    keys = List.copyOf(keys);
    defaults = Map.copyOf(defaults);
    Map<String, List<String>> byEnv = new TreeMap<>();
    for (ConfigKey key : keys) {
      Stream.concat(Stream.of(key.envName()), key.fileEnvName().stream())
          .forEach(
              envName -> byEnv.computeIfAbsent(envName, env -> new ArrayList<>()).add(key.name()));
    }
    byEnv.forEach((env, names) -> {
      if (names.size() > 1) {
        throw new ConfigException(
            "keys " + String.join(", ", names) + " share the environment name " + env);
      }
    });
    for (String name : defaults.keySet()) {
      if (find(keys, name).isEmpty()) {
        throw new ConfigException("default for unknown configuration key " + name);
      }
    }
  }

  public Optional<ConfigKey> key(String name) {
    return find(keys, name);
  }

  Map<String, ConfigKey> byEnvName() {
    Map<String, ConfigKey> out = new LinkedHashMap<>();
    keys.forEach(key -> out.put(key.envName(), key));
    return out;
  }

  Map<String, ConfigKey> byFileEnvName() {
    Map<String, ConfigKey> out = new LinkedHashMap<>();
    keys.forEach(key -> key.fileEnvName().ifPresent(fileEnv -> out.put(fileEnv, key)));
    return out;
  }

  Map<String, ConfigKey> byFlagName() {
    Map<String, ConfigKey> out = new LinkedHashMap<>();
    keys.forEach(key -> out.put(key.flagName(), key));
    return out;
  }

  private static Optional<ConfigKey> find(List<ConfigKey> keys, String name) {
    return keys.stream().filter(key -> key.name().equals(name)).findFirst();
  }
}
