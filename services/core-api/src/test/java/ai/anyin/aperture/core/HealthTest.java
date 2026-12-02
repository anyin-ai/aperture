package ai.anyin.aperture.core;

import static org.junit.jupiter.api.Assertions.assertEquals;

import java.io.IOException;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import org.junit.jupiter.api.MethodOrderer;
import org.junit.jupiter.api.Order;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.TestMethodOrder;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.boot.testcontainers.service.connection.ServiceConnection;
import org.testcontainers.junit.jupiter.Container;
import org.testcontainers.junit.jupiter.Testcontainers;
import org.testcontainers.postgresql.PostgreSQLContainer;

@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
@Testcontainers
@TestMethodOrder(MethodOrderer.OrderAnnotation.class)
class HealthTest {
  @Container @ServiceConnection
  static final PostgreSQLContainer POSTGRES = new PostgreSQLContainer("postgres:18.7-alpine");

  @LocalServerPort int port;

  private HttpResponse<String> get(String path) throws IOException, InterruptedException {
    try (HttpClient client = HttpClient.newHttpClient()) {
      return client.send(
          HttpRequest.newBuilder(URI.create("http://localhost:" + port + path)).build(),
          HttpResponse.BodyHandlers.ofString());
    }
  }

  @Test
  @Order(1)
  void healthIsOkWhenPostgresAnswers() throws Exception {
    HttpResponse<String> response = get("/api/v1/health");
    assertEquals(200, response.statusCode());
    assertEquals("{\"status\":\"ok\"}", response.body());
  }

  @Test
  @Order(2)
  void flywayAppliedTheBaseline() throws Exception {
    try (var connection = POSTGRES.createConnection("");
        var result =
            connection
                .createStatement()
                .executeQuery("SELECT version FROM flyway_schema_history WHERE success")) {
      result.next();
      assertEquals("1", result.getString(1));
    }
  }

  @Test
  @Order(3)
  void livenessDoesNotDependOnPostgres() throws Exception {
    HttpResponse<String> response = get("/actuator/health/liveness");
    assertEquals(200, response.statusCode());
  }

  @Test
  @Order(4)
  void healthIsUnavailableWhenPostgresIsStopped() throws Exception {
    POSTGRES.stop();
    HttpResponse<String> response = get("/api/v1/health");
    assertEquals(503, response.statusCode());
    assertEquals("{\"status\":\"unavailable\"}", response.body());
    assertEquals(200, get("/actuator/health/liveness").statusCode());
  }
}
