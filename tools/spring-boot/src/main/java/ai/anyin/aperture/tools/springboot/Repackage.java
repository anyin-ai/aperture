package ai.anyin.aperture.tools.springboot;

import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.attribute.FileTime;
import java.util.Arrays;
import java.util.List;
import org.springframework.boot.loader.tools.Layers;
import org.springframework.boot.loader.tools.Library;
import org.springframework.boot.loader.tools.LibraryScope;
import org.springframework.boot.loader.tools.Repackager;

public final class Repackage {
  private static final FileTime REPRODUCIBLE_TIME = FileTime.fromMillis(315532800000L);

  private Repackage() {}

  public static void main(String[] args) throws IOException {
    if (args.length < 3) {
      throw new IllegalArgumentException(
          "usage: repackage <application jar> <output jar> <main class> [library jar...]");
    }
    Path source = Path.of(args[0]);
    File output = new File(args[1]);
    String mainClass = args[2];
    List<File> libraries = Arrays.stream(args, 3, args.length).map(File::new).toList();

    Path copy = Files.createTempFile("application", ".jar");
    try {
      Files.copy(source, copy, StandardCopyOption.REPLACE_EXISTING);
      Repackager repackager = new Repackager(copy.toFile());
      repackager.setMainClass(mainClass);
      repackager.setLayers(Layers.IMPLICIT);
      repackager.setBackupSource(false);
      repackager.repackage(
          output,
          callback -> {
            for (File library : libraries) {
              callback.library(
                  new Library(
                      libraryName(library),
                      library,
                      LibraryScope.RUNTIME,
                      null,
                      false,
                      false,
                      true));
            }
          },
          REPRODUCIBLE_TIME);
    } finally {
      Files.deleteIfExists(copy);
    }
  }

  static String libraryName(File library) {
    return library.getName().replaceFirst("^processed_", "");
  }
}
