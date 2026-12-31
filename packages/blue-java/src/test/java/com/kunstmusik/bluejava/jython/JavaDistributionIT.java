package com.kunstmusik.bluejava.jython;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;
import java.util.regex.Pattern;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

class JavaDistributionIT {
    private static final Path ROOT = Path.of(System.getProperty("blue.distribution"));
    private static final Path JAR = Path.of(System.getProperty("blue.shadedJar"));
    private static final Path RESOURCES = Path.of("src/main/resources");
    private static final String PYTHON_JAR_PREFIX = "jython/pythonLib/";
    private static final Path PYTHON_LIB = RESOURCES.resolve(PYTHON_JAR_PREFIX);

    @Test
    void distributionContainsExactBuildOutputsAndLegalInputs() throws IOException {
        Map<Path, Path> inputs = new TreeMap<>();
        inputs.put(Path.of("blue-java.jar"), JAR);
        for (String file : new String[]{"THIRD_PARTY_NOTICES.md", "NOTICE-BLUE-JAVA.txt"}) {
            inputs.put(Path.of(file), RESOURCES.resolve("META-INF").resolve(file));
        }
        inputs.put(Path.of("source/pom.xml"), Path.of("pom.xml"));
        inputs.put(Path.of("source/LICENSE"), Path.of("LICENSE"));
        for (String license : new String[]{
                "Apache-2.0.txt", "BSD-2-Clause.txt", "EPL-1.0.txt", "EPL-2.0.txt", "GPL-2.0.txt",
                "Jython-LICENSE.txt", "jsoup-MIT.txt", "MPL-2.0.txt", "slf4j-MIT.txt",
                "wxWindows-Library-License-3.1.txt"}) {
            inputs.put(Path.of("licenses", license), Path.of("../../LICENSES", license));
        }
        addFiles(inputs, PYTHON_LIB, Path.of("pythonLib"));
        addFiles(inputs, Path.of("src/main/java"), Path.of("source/java"));
        assertExactDistribution(ROOT, inputs);
    }

    @Test
    void rejectsIncompleteAlteredOrContaminatedDistribution(@TempDir Path temp) throws IOException {
        Path root = Files.createDirectory(temp.resolve("distribution"));
        Path relative = Path.of("pythonLib", "example.py");
        Path staged = root.resolve(relative);
        Path source = Files.writeString(temp.resolve("example.py"), "example = 1");
        Path extra = root.resolve("stale.txt");
        Files.createDirectories(staged.getParent());
        Map<Path, Path> inputs = Map.of(relative, source);

        assertTrue(assertThrows(AssertionError.class, () -> assertExactDistribution(root, inputs))
                .getMessage().contains("Missing distribution file " + relative));
        Files.writeString(staged, "example = 2");
        assertTrue(assertThrows(AssertionError.class, () -> assertExactDistribution(root, inputs))
                .getMessage().contains("Changed distribution file " + relative));
        Files.copy(source, staged, StandardCopyOption.REPLACE_EXISTING);
        Files.writeString(extra, "stale");
        assertTrue(assertThrows(AssertionError.class, () -> assertExactDistribution(root, inputs))
                .getMessage().contains("Unexpected distribution files [stale.txt]"));
        Files.delete(extra);
        assertExactDistribution(root, inputs);
    }

    private static void assertExactDistribution(Path root, Map<Path, Path> inputs) throws IOException {
        Map<Path, Path> actual = new TreeMap<>();
        addFiles(actual, root, Path.of(""));
        var expectedDirectories = new TreeSet<Path>();
        for (var input : inputs.entrySet()) {
            Path relative = input.getKey();
            assertNotNull(actual.remove(relative), "Missing distribution file " + relative);
            assertEquals(-1, Files.mismatch(input.getValue(), root.resolve(relative)),
                    "Changed distribution file " + relative);
            for (Path directory = relative.getParent(); directory != null; directory = directory.getParent()) {
                expectedDirectories.add(directory);
            }
        }
        assertTrue(actual.isEmpty(), () -> "Unexpected distribution files " + actual.keySet());
        try (var files = Files.walk(root)) {
            var directories = files.filter(Files::isDirectory)
                    .filter(path -> !path.equals(root))
                    .map(root::relativize)
                    .sorted()
                    .toList();
            assertEquals(expectedDirectories.stream().toList(), directories, "Distribution directories");
        }
    }

    @Test
    void standaloneNoticesReferToFilesInTheDistribution() throws IOException {
        var links = Pattern.compile("\\]\\(([^)]+)\\)")
                .matcher(Files.readString(ROOT.resolve("THIRD_PARTY_NOTICES.md")));
        assertTrue(links.find(), "Expected links in the distribution notices");
        do {
            Path target = ROOT.resolve(links.group(1)).normalize();
            assertTrue(target.startsWith(ROOT) && Files.exists(target), links.group(1));
        } while (links.find());
    }

    @Test
    void shadedJarKeepsItsEntryPointNoticesAndPythonSources() throws IOException {
        try (JarFile jar = new JarFile(ROOT.resolve("blue-java.jar").toFile())) {
            assertEquals("com.kunstmusik.bluejava.BlueJavaMain",
                    jar.getManifest().getMainAttributes().getValue("Main-Class"));
            for (String file : new String[]{
                    "META-INF/LICENSE-BLUE-JAVA-EPL-2.0.txt",
                    "META-INF/NOTICE-BLUE-JAVA.txt",
                    "META-INF/THIRD_PARTY_NOTICES.md"}) {
                assertEntryMatches(jar, file, RESOURCES.resolve(file));
            }
            Map<Path, Path> pythonFiles = new TreeMap<>();
            addFiles(pythonFiles, PYTHON_LIB, Path.of(""));
            var expectedEntries = pythonFiles.keySet().stream()
                    .map(JavaDistributionIT::pythonJarEntryName)
                    .sorted()
                    .toList();
            var actualEntries = jar.stream()
                    .filter(entry -> !entry.isDirectory())
                    .map(JarEntry::getName)
                    .filter(name -> name.startsWith(PYTHON_JAR_PREFIX))
                    .sorted()
                    .toList();
            assertEquals(expectedEntries, actualEntries, "Embedded Python library inventory");
            for (var file : pythonFiles.entrySet()) {
                assertEntryMatches(jar, pythonJarEntryName(file.getKey()), file.getValue());
            }
        }
    }

    private static void addFiles(Map<Path, Path> into, Path root, Path prefix) throws IOException {
        try (var files = Files.walk(root)) {
            for (Path file : files.toList()) {
                assertFalse(Files.isSymbolicLink(file), file.toString());
                if (!Files.isDirectory(file)) {
                    assertTrue(Files.isRegularFile(file), file.toString());
                    into.put(prefix.resolve(root.relativize(file)), file);
                }
            }
        }
    }

    private static String pythonJarEntryName(Path relative) {
        return PYTHON_JAR_PREFIX + relative.toString().replace('\\', '/');
    }

    private static void assertEntryMatches(JarFile jar, String name, Path file) throws IOException {
        var entry = jar.getJarEntry(name);
        assertNotNull(entry, name);
        try (var input = jar.getInputStream(entry)) {
            assertArrayEquals(Files.readAllBytes(file), input.readAllBytes(), name);
        }
    }
}
