package ai.anyin.aperture.core;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

import ai.anyin.aperture.platform.config.ConfigException;
import ai.anyin.aperture.platform.config.ConfigLoader;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class CoreApiConfigTest {
  private static final String URL = "database-url-from-the-environment";

  @Test
  void mapsTheKeysToSpringProperties() {
    var config =
        ConfigLoader.load(
            CoreApiConfig.SCHEMA, List.of(), Map.of("APERTURE_DATABASE_URL", URL), null);
    assertEquals(
        Map.of("spring.datasource.url", URL, "logging.level.root", "info"),
        CoreApiConfig.springProperties(config));
  }

  @Test
  void theFileSetsTheLogLevel(@TempDir Path dir) throws Exception {
    Path file = Files.writeString(dir.resolve("core-api.yaml"), "log:\n  level: warn\n");
    var config =
        ConfigLoader.load(
            CoreApiConfig.SCHEMA, List.of(), Map.of("APERTURE_DATABASE_URL", URL), file);
    assertEquals("warn", CoreApiConfig.springProperties(config).get("logging.level.root"));
  }

  @Test
  void aMissingDatabaseUrlNamesItsEnvironmentVariable() {
    var error =
        assertThrows(
            ConfigException.class,
            () -> ConfigLoader.load(CoreApiConfig.SCHEMA, List.of(), Map.of(), null));
    assertEquals(
        "missing configuration key database.url (set APERTURE_DATABASE_URL)", error.getMessage());
  }

  @Test
  void theDatabaseUrlIsRefusedFromTheFile(@TempDir Path dir) throws Exception {
    Path file = Files.writeString(dir.resolve("core-api.yaml"), "database:\n  url: " + URL + "\n");
    assertThrows(
        ConfigException.class,
        () -> ConfigLoader.load(CoreApiConfig.SCHEMA, List.of(), Map.of(), file));
  }
}
