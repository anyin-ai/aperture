package ai.anyin.aperture.platform.config;

import java.io.IOException;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import org.jspecify.annotations.Nullable;
import org.yaml.snakeyaml.LoaderOptions;
import org.yaml.snakeyaml.Yaml;
import org.yaml.snakeyaml.constructor.SafeConstructor;

public final class ConfigLoader {
  private ConfigLoader() {}

  public static ResolvedConfig load(
      ConfigSchema schema, List<String> args, Map<String, String> env, @Nullable Path file) {
    Map<String, String> values = new LinkedHashMap<>(schema.defaults());
    if (file != null && Files.exists(file)) {
      fromFile(schema, file).forEach(values::put);
    }
    fromEnv(schema, env).forEach(values::put);
    fromArgs(schema, args).forEach(values::put);
    for (ConfigKey key : schema.keys()) {
      if (!values.containsKey(key.name())) {
        throw new ConfigException(
            "missing configuration key " + key.name() + " (set " + key.envName() + ")");
      }
    }
    return new ResolvedConfig(values);
  }

  private static Map<String, String> fromFile(ConfigSchema schema, Path file) {
    Object root;
    try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
      root = new Yaml(new SafeConstructor(new LoaderOptions())).load(reader);
    } catch (IOException | RuntimeException e) {
      throw new ConfigException("cannot read configuration file " + file, e);
    }
    Map<String, String> flat = new TreeMap<>();
    if (root != null) {
      if (!(root instanceof Map<?, ?> map)) {
        throw new ConfigException("configuration file " + file + " is not a mapping");
      }
      flatten("", map, flat);
    }
    for (String name : flat.keySet()) {
      ConfigKey key =
          schema
              .key(name)
              .orElseThrow(
                  () -> new ConfigException("unknown configuration key " + name + " in file"));
      if (key.secret()) {
        throw new ConfigException(
            name + " is a secret and may only come from the environment, not from the file");
      }
    }
    return flat;
  }

  private static void flatten(String prefix, Map<?, ?> map, Map<String, String> out) {
    for (Map.Entry<?, ?> entry : map.entrySet()) {
      String path =
          prefix.isEmpty() ? String.valueOf(entry.getKey()) : prefix + "." + entry.getKey();
      Object value = entry.getValue();
      if (value instanceof Map<?, ?> inner) {
        flatten(path, inner, out);
      } else {
        out.put(path, String.valueOf(value));
      }
    }
  }

  private static Map<String, String> fromEnv(ConfigSchema schema, Map<String, String> env) {
    Map<String, ConfigKey> known = schema.byEnvName();
    Map<String, ConfigKey> knownFiles = schema.byFileEnvName();
    Map<String, String> out = new TreeMap<>();
    new TreeMap<>(env)
        .forEach((name, value) -> {
          if (!name.startsWith(ConfigKey.ENV_PREFIX)) {
            return;
          }
          ConfigKey key = known.get(name);
          if (key != null) {
            out.put(key.name(), value);
            return;
          }
          ConfigKey fileKey = knownFiles.get(name);
          if (fileKey == null) {
            throw new ConfigException("unknown configuration variable " + name);
          }
          if (env.containsKey(fileKey.envName())) {
            throw new ConfigException("set " + fileKey.envName() + " or " + name + ", not both");
          }
          out.put(fileKey.name(), readSecretFile(name, value));
        });
    return out;
  }

  private static String readSecretFile(String envName, String path) {
    String content;
    try {
      content = Files.readString(Path.of(path), StandardCharsets.UTF_8);
    } catch (IOException | RuntimeException e) {
      throw new ConfigException("cannot read the file " + path + " named by " + envName, e);
    }
    return content.replaceFirst("[\\r\\n]+$", "");
  }

  private static Map<String, String> fromArgs(ConfigSchema schema, List<String> args) {
    Map<String, ConfigKey> known = schema.byFlagName();
    Map<String, String> out = new LinkedHashMap<>();
    for (int i = 0; i < args.size(); i++) {
      String arg = args.get(i);
      String flag = arg;
      String value;
      int eq = arg.indexOf('=');
      if (eq > 0) {
        flag = arg.substring(0, eq);
        value = arg.substring(eq + 1);
      } else if (i + 1 < args.size()) {
        value = args.get(++i);
      } else {
        throw new ConfigException("flag " + arg + " needs a value");
      }
      ConfigKey key = known.get(flag);
      if (key == null) {
        throw new ConfigException("unknown flag " + flag);
      }
      if (key.secret()) {
        throw new ConfigException(
            key.name() + " is a secret and may only come from the environment, not from a flag");
      }
      out.put(key.name(), value);
    }
    return out;
  }
}
