package ai.anyin.aperture.core;

import ai.anyin.aperture.platform.config.ConfigException;
import ai.anyin.aperture.platform.config.ConfigLoader;
import ai.anyin.aperture.platform.config.ResolvedConfig;
import java.nio.file.Path;
import java.util.List;
import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;
import org.springframework.core.env.MapPropertySource;
import org.springframework.core.env.StandardEnvironment;

@SpringBootApplication
public class CoreApiApplication {
  static final Path CONFIG_FILE = Path.of("/etc/aperture/core-api.yaml");

  public static void main(String[] args) {
    ResolvedConfig config;
    try {
      config = ConfigLoader.load(CoreApiConfig.SCHEMA, List.of(args), System.getenv(), CONFIG_FILE);
    } catch (ConfigException e) {
      System.err.println("core-api: " + e.getMessage());
      System.exit(2);
      return;
    }
    StandardEnvironment environment = new StandardEnvironment();
    environment
        .getPropertySources()
        .addFirst(new MapPropertySource("aperture", CoreApiConfig.springProperties(config)));
    SpringApplication application = new SpringApplication(CoreApiApplication.class);
    application.setEnvironment(environment);
    application.run();
  }
}
