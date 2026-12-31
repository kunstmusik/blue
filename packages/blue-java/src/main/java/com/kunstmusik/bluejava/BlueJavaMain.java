package com.kunstmusik.bluejava;

import com.kunstmusik.bluejava.cli.RuntimeOptions;
import com.kunstmusik.bluejava.transport.JeroMqRuntimeServer;

import java.io.InputStream;
import java.io.PrintStream;

public final class BlueJavaMain {
    private BlueJavaMain() {
    }

    public static void main(String[] args) throws Exception {
        RuntimeOptions options;

        try {
            options = RuntimeOptions.parse(args);
        } catch (IllegalArgumentException ex) {
            System.err.println(ex.getMessage());
            System.err.println();
            System.err.println(RuntimeOptions.helpText());
            System.exit(2);
            return;
        }

        if (options.isHelp()) {
            System.out.println(RuntimeOptions.helpText());
            return;
        }

        if (options.isStdio()) {
            ProcessHandle parent = ProcessHandle.current().parent()
                    .filter(handle -> options.getParentPid() == null || handle.pid() == options.getParentPid())
                    .orElseThrow(() -> new IllegalStateException("Stdio parent missing or changed"));
            // The JVM's daemon process watcher remains active during blocked guest calls.
            // An orphan cannot safely wait for guest shutdown hooks or pipe reads.
            parent.onExit().thenRun(() -> Runtime.getRuntime().halt(1));
            // Reserve the original pipes before initializing either guest runtime.
            InputStream requests = System.in;
            PrintStream replies = System.out;
            System.setIn(InputStream.nullInputStream());
            System.setOut(System.err);
            new JeroMqRuntimeServer(options).runStdio(requests, replies);
        } else {
            new JeroMqRuntimeServer(options).run();
        }
    }
}
