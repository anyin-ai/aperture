package ai.anyin.aperture.platform.config;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class ConfigLoaderTest {
  static final ConfigSchema SCHEMA =
      new ConfigSchema(
          List.of(
              ConfigKey.plain("edge.port"),
              ConfigKey.secret("database.url"),
              ConfigKey.plain("log.level")),
          Map.of("edge.port", "8080", "log.level", "info"));

  static final Map<String, String> DB = Map.of("APERTURE_DATABASE_URL", "jdbc:postgresql://db/a");

  @TempDir Path dir;

  Path yaml(String body) throws IOException {
    Path file = dir.resolve("config.yaml");
    Files.writeString(file, body);
    return file;
  }

  static Map<String, String> env(String... pairs) {
    Map<String, String> out = new java.util.HashMap<>(DB);
    for (int i = 0; i < pairs.length; i += 2) {
      out.put(pairs[i], pairs[i + 1]);
    }
    return out;
  }

  @Test
  void envNamesJoinSegmentsWithOneUnderscore() {
    assertEquals("APERTURE_DATABASE_URL", ConfigKey.plain("database.url").envName());
    assertEquals("APERTURE_EDGE_PORT", ConfigKey.plain("edge.port").envName());
    assertEquals("APERTURE_LOG_LEVEL", ConfigKey.plain("log.level").envName());
  }

  @Test
  void flagNamesUseDashes() {
    assertEquals("--database-url", ConfigKey.plain("database.url").flagName());
  }

  @Test
  void defaultsApplyWhenNothingIsSet() {
    ResolvedConfig config = ConfigLoader.load(SCHEMA, List.of(), env(), null);
    assertEquals("8080", config.get("edge.port"));
    assertEquals("info", config.get("log.level"));
  }

  @Test
  void missingFileIsSkipped() {
    ResolvedConfig config = ConfigLoader.load(SCHEMA, List.of(), env(), dir.resolve("absent.yaml"));
    assertEquals("8080", config.get("edge.port"));
  }

  @Test
  void fileBeatsDefault() throws IOException {
    ResolvedConfig config =
        ConfigLoader.load(SCHEMA, List.of(), env(), yaml("edge:\n  port: 9000\n"));
    assertEquals("9000", config.get("edge.port"));
  }

  @Test
  void envBeatsFile() throws IOException {
    ResolvedConfig config =
        ConfigLoader.load(
            SCHEMA, List.of(), env("APERTURE_EDGE_PORT", "9100"), yaml("edge:\n  port: 9000\n"));
    assertEquals("9100", config.get("edge.port"));
  }

  @Test
  void flagBeatsEnv() {
    ResolvedConfig config =
        ConfigLoader.load(
            SCHEMA, List.of("--edge-port", "9200"), env("APERTURE_EDGE_PORT", "9100"), null);
    assertEquals("9200", config.get("edge.port"));
  }

  @Test
  void flagWithEqualsSign() {
    ResolvedConfig config = ConfigLoader.load(SCHEMA, List.of("--log-level=debug"), env(), null);
    assertEquals("debug", config.get("log.level"));
  }

  @Test
  void secretComesFromEnv() {
    assertEquals(
        "jdbc:postgresql://db/a",
        ConfigLoader.load(SCHEMA, List.of(), env(), null).get("database.url"));
  }

  Path secretFile(String body) throws IOException {
    Path file = dir.resolve("db-url");
    Files.writeString(file, body);
    return file;
  }

  static Map<String, String> envWithoutDb(String... pairs) {
    Map<String, String> out = new java.util.HashMap<>();
    for (int i = 0; i < pairs.length; i += 2) {
      out.put(pairs[i], pairs[i + 1]);
    }
    return out;
  }

  @Test
  void secretFileNamesAreTheEnvNameWithFile() {
    assertEquals(
        Optional.of("APERTURE_DATABASE_URL_FILE"), ConfigKey.secret("database.url").fileEnvName());
    assertEquals(Optional.empty(), ConfigKey.plain("edge.port").fileEnvName());
  }

  @Test
  void secretComesFromTheFileItsFileVariableNames() throws IOException {
    Path file = secretFile("jdbc:postgresql://db/a\n");
    ResolvedConfig config =
        ConfigLoader.load(
            SCHEMA, List.of(), envWithoutDb("APERTURE_DATABASE_URL_FILE", file.toString()), null);
    assertEquals("jdbc:postgresql://db/a", config.get("database.url"));
  }

  @Test
  void secretFileKeepsInnerWhitespace() throws IOException {
    Path file = secretFile(" a b\r\n\n");
    ResolvedConfig config =
        ConfigLoader.load(
            SCHEMA, List.of(), envWithoutDb("APERTURE_DATABASE_URL_FILE", file.toString()), null);
    assertEquals(" a b", config.get("database.url"));
  }

  @Test
  void secretSetBothDirectlyAndByFileFails() throws IOException {
    Path file = secretFile("jdbc:postgresql://db/a");
    ConfigException e =
        assertThrows(
            ConfigException.class,
            () ->
                ConfigLoader.load(
                    SCHEMA, List.of(), env("APERTURE_DATABASE_URL_FILE", file.toString()), null));
    assertEquals(
        "set APERTURE_DATABASE_URL or APERTURE_DATABASE_URL_FILE, not both", e.getMessage());
  }

  @Test
  void unreadableSecretFileFailsAndNamesTheVariable() {
    ConfigException e =
        assertThrows(
            ConfigException.class,
            () ->
                ConfigLoader.load(
                    SCHEMA,
                    List.of(),
                    envWithoutDb("APERTURE_DATABASE_URL_FILE", "/nonexistent/db-url"),
                    null));
    assertEquals(
        "cannot read the file /nonexistent/db-url named by APERTURE_DATABASE_URL_FILE",
        e.getMessage());
  }

  @Test
  void plainKeyHasNoFileVariable() {
    ConfigException e =
        assertThrows(
            ConfigException.class,
            () ->
                ConfigLoader.load(
                    SCHEMA, List.of(), env("APERTURE_EDGE_PORT_FILE", "/run/secrets/port"), null));
    assertEquals("unknown configuration variable APERTURE_EDGE_PORT_FILE", e.getMessage());
  }

  @Test
  void keySharingAnEnvNameWithASecretFileVariableIsRefused() {
    ConfigException e =
        assertThrows(
            ConfigException.class,
            () ->
                new ConfigSchema(
                    List.of(ConfigKey.secret("database.url"), ConfigKey.plain("database.url_file")),
                    Map.of()));
    assertEquals(
        "keys database.url, database.url_file share the environment name"
            + " APERTURE_DATABASE_URL_FILE",
        e.getMessage());
  }

  @Test
  void unrelatedEnvIsIgnored() {
    ResolvedConfig config =
        ConfigLoader.load(SCHEMA, List.of(), env("HOME", "/root", "APERTUREX", "1"), null);
    assertEquals("8080", config.get("edge.port"));
  }

  @Test
  void unknownEnvKeyFails() {
    ConfigException e =
        assertThrows(
            ConfigException.class,
            () -> ConfigLoader.load(SCHEMA, List.of(), env("APERTURE_EDGE_PROT", "1"), null));
    assertEquals("unknown configuration variable APERTURE_EDGE_PROT", e.getMessage());
  }

  @Test
  void doubleUnderscoreIsNotAKnownName() {
    assertThrows(
        ConfigException.class,
        () -> ConfigLoader.load(SCHEMA, List.of(), env("APERTURE_DATABASE__URL", "x"), null));
  }

  @Test
  void unknownFileKeyFails() throws IOException {
    Path file = yaml("edge:\n  port: 9000\n  host: x\n");
    ConfigException e =
        assertThrows(
            ConfigException.class, () -> ConfigLoader.load(SCHEMA, List.of(), env(), file));
    assertEquals("unknown configuration key edge.host in file", e.getMessage());
  }

  @Test
  void secretInFileFails() throws IOException {
    Path file = yaml("database:\n  url: jdbc:postgresql://db/a\n");
    assertThrows(ConfigException.class, () -> ConfigLoader.load(SCHEMA, List.of(), env(), file));
  }

  @Test
  void secretAsFlagFails() {
    assertThrows(
        ConfigException.class,
        () -> ConfigLoader.load(SCHEMA, List.of("--database-url", "x"), env(), null));
  }

  @Test
  void unknownFlagFails() {
    assertThrows(
        ConfigException.class,
        () -> ConfigLoader.load(SCHEMA, List.of("--edge-prot", "1"), env(), null));
  }

  @Test
  void missingRequiredKeyFails() {
    ConfigException e =
        assertThrows(
            ConfigException.class, () -> ConfigLoader.load(SCHEMA, List.of(), Map.of(), null));
    assertEquals(
        "missing configuration key database.url (set APERTURE_DATABASE_URL)", e.getMessage());
  }

  @Test
  void keysSharingAnEnvNameAreRefused() {
    assertThrows(
        ConfigException.class,
        () ->
            new ConfigSchema(
                List.of(
                    ConfigKey.plain("database.pool_size"), ConfigKey.plain("database.pool.size")),
                Map.of()));
  }
}
