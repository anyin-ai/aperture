package ai.anyin.aperture.core;

import static com.tngtech.archunit.base.DescribedPredicate.not;
import static com.tngtech.archunit.core.domain.JavaClass.Predicates.resideInAPackage;
import static com.tngtech.archunit.core.domain.JavaClass.Predicates.resideInAnyPackage;
import static com.tngtech.archunit.lang.syntax.ArchRuleDefinition.noClasses;

import com.tngtech.archunit.core.domain.JavaClasses;
import com.tngtech.archunit.core.importer.ClassFileImporter;
import com.tngtech.archunit.core.importer.ImportOption;
import org.junit.jupiter.api.Test;
import org.springframework.modulith.core.ApplicationModules;

class ArchitectureTest {
  private static final JavaClasses CLASSES =
      new ClassFileImporter()
          .withImportOption(ImportOption.Predefined.DO_NOT_INCLUDE_TESTS)
          .importPackages("ai.anyin.aperture.core");

  @Test
  void domainCodeImportsNoAdapter() {
    noClasses()
        .that()
        .resideInAPackage("ai.anyin.aperture.core..domain..")
        .should()
        .dependOnClassesThat()
        .resideInAnyPackage(
            "ai.anyin.aperture.core..adapter..",
            "org.springframework..",
            "org.flywaydb..",
            "org.postgresql..",
            "java.sql..",
            "javax.sql..",
            "jakarta..",
            "tools.jackson..",
            "com.fasterxml.jackson..")
        .allowEmptyShould(true)
        .check(CLASSES);
  }

  @Test
  void coreApiImportsNoOtherService() {
    noClasses()
        .should()
        .dependOnClassesThat(
            resideInAPackage("ai.anyin.aperture..")
                .and(
                    not(
                        resideInAnyPackage(
                            "ai.anyin.aperture.core..", "ai.anyin.aperture.platform.."))))
        .check(CLASSES);
  }

  @Test
  void modulesRespectTheirBoundaries() {
    ApplicationModules.of(CoreApiApplication.class).verify();
  }
}
