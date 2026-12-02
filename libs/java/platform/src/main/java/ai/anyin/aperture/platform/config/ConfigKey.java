package ai.anyin.aperture.platform.config;

import java.util.Locale;
import java.util.Optional;

public record ConfigKey(String name, boolean secret) {
  public static final String ENV_PREFIX = "APERTURE_";
  public static final String FILE_SUFFIX = "_FILE";

  public static ConfigKey plain(String name) {
    return new ConfigKey(name, false);
  }

  public static ConfigKey secret(String name) {
    return new ConfigKey(name, true);
  }

  public String envName() {
    return ENV_PREFIX + name.replace('.', '_').toUpperCase(Locale.ROOT);
  }

  public Optional<String> fileEnvName() {
    return secret ? Optional.of(envName() + FILE_SUFFIX) : Optional.empty();
  }

  public String flagName() {
    return "--" + name.replace('.', '-').replace('_', '-');
  }
}
