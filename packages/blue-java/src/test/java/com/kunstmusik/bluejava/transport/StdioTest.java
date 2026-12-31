package com.kunstmusik.bluejava.transport;

import com.fasterxml.jackson.databind.ObjectMapper;
import com.kunstmusik.bluejava.BlueJavaMain;
import com.kunstmusik.bluejava.cli.RuntimeOptions;
import org.junit.jupiter.api.Test;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;

import static org.junit.jupiter.api.Assertions.*;

class StdioTest {
    private static final String[] ARGS = {"--stdio", "--auth-token", "secret"};
    private static final String HEALTH = """
            {"id":"é","authToken":"secret","method":"runtime.health","params":{}}
            """;

    @Test
    void rejectsEndpointsAndMissingToken() {
        assertThrows(IllegalArgumentException.class, () -> RuntimeOptions.parse(new String[]{"--stdio"}));
        for (String endpoint : new String[]{"--control-endpoint", "--event-endpoint"}) {
            assertThrows(IllegalArgumentException.class, () -> RuntimeOptions.parse(
                    new String[]{"--stdio", "--auth-token", "secret", endpoint, "tcp://localhost:1234"}));
        }
    }

    @Test
    void malformedShutdownCannotStopSession() throws IOException {
        String shutdown = HEALTH.replace("runtime.health", "runtime.shutdown");
        String requests = shutdown.replace("\"é\"", "42") + shutdown.replace("\"é\"", "true")
                + shutdown.strip() + " {}\n" + HEALTH;
        var replies = new ByteArrayOutputStream();
        new JeroMqRuntimeServer(RuntimeOptions.parse(ARGS)).runStdio(
                new ByteArrayInputStream(requests.getBytes(StandardCharsets.UTF_8)), new PrintStream(replies));
        var lines = replies.toString(StandardCharsets.UTF_8).lines().toList();
        assertEquals(4, lines.size());
        var mapper = new ObjectMapper();
        for (String line : lines.subList(0, 3)) {
            assertEquals("PROTOCOL_ERROR", mapper.readTree(line).at("/error/code").asText());
        }
        assertTrue(mapper.readTree(lines.get(3)).get("ok").asBoolean());
    }

    @Test
    void invalidJythonPathLeavesClojureAvailable() throws IOException {
        var mapper = new ObjectMapper();
        var request = mapper.createObjectNode().put("authToken", "secret").put("id", "1")
                .put("method", "session.init");
        request.putObject("params").put("jythonPythonLibRoot", "bad\0path");
        String init = request.toString();
        request.put("id", "2").put("method", "clojure.evalScoreObject");
        request.putObject("params").put("code", "(def score \"i1 0 2\")");
        String requests = init + "\n" + request + "\n";
        var replies = new ByteArrayOutputStream();
        new JeroMqRuntimeServer(RuntimeOptions.parse(ARGS)).runStdio(
                new ByteArrayInputStream(requests.getBytes(StandardCharsets.UTF_8)), new PrintStream(replies));
        var lines = replies.toString(StandardCharsets.UTF_8).lines().toList();
        assertEquals("false", mapper.readTree(lines.get(0)).at("/result/jythonReady").asText());
        assertEquals("i1 0 2", mapper.readTree(lines.get(1)).at("/result/scoreText").asText());
    }

    @Test
    void rejectsChangedParentBeforeOpeningPipes() {
        var options = RuntimeOptions.parse(new String[]{"--stdio", "--auth-token", "secret", "--parent-pid", "1"});
        assertEquals(1L, options.getParentPid());
        String self = Long.toString(ProcessHandle.current().pid());
        assertThrows(IllegalStateException.class, () -> BlueJavaMain.main(
                new String[]{"--stdio", "--auth-token", "secret", "--parent-pid", self}));
    }

    @Test
    void isolatesGuestStreamsAndStopsAfterShutdown() throws Exception {
        String requests = "null\n" + HEALTH.replace("secret", "wrong") + HEALTH
                + HEALTH.replace("runtime.health", "runtime.shutdown") + HEALTH;
        InputStream originalIn = System.in;
        PrintStream originalOut = System.out;
        PrintStream originalErr = System.err;
        ByteArrayOutputStream replies = new ByteArrayOutputStream();
        ByteArrayOutputStream diagnostics = new ByteArrayOutputStream();
        try {
            System.setIn(new ByteArrayInputStream(requests.getBytes(StandardCharsets.UTF_8)));
            System.setOut(new PrintStream(replies));
            System.setErr(new PrintStream(diagnostics));
            BlueJavaMain.main(ARGS);
            System.out.println("guest write");
            assertEquals(-1, System.in.read());
        } finally {
            System.setIn(originalIn);
            System.setOut(originalOut);
            System.setErr(originalErr);
        }
        assertTrue(diagnostics.toString(StandardCharsets.UTF_8).contains("guest write"));
        var lines = replies.toString(StandardCharsets.UTF_8).lines().toList();
        assertEquals(4, lines.size());
        var mapper = new ObjectMapper();
        assertEquals("PROTOCOL_ERROR", mapper.readTree(lines.get(0)).at("/error/code").asText());
        assertEquals("AUTH_FAILED", mapper.readTree(lines.get(1)).at("/error/code").asText());
        assertEquals("é", mapper.readTree(lines.get(2)).get("id").asText());
        assertTrue(mapper.readTree(lines.get(2)).get("ok").asBoolean());
        assertTrue(mapper.readTree(lines.get(3)).at("/result/accepted").asBoolean());
    }

    @Test
    void boundsRequestsAndOnlyAcceptsEofBetweenFrames() throws IOException {
        var server = new JeroMqRuntimeServer(RuntimeOptions.parse(ARGS));
        var replies = new PrintStream(new ByteArrayOutputStream());
        server.runStdio(InputStream.nullInputStream(), replies);
        assertThrows(IOException.class, () -> server.runStdio(
                new ByteArrayInputStream(HEALTH.strip().getBytes(StandardCharsets.UTF_8)), replies));
        IOException error = assertThrows(IOException.class, () -> server.runStdio(
                new ByteArrayInputStream(new byte[JeroMqRuntimeServer.MAX_FRAME_BYTES + 1]), replies));
        assertTrue(error.getMessage().contains("8 MiB"));
    }
}
