import java.awt.Point;
import java.awt.Robot;
import java.awt.event.InputEvent;
import java.awt.event.KeyEvent;
import java.io.BufferedReader;
import java.io.InputStreamReader;

/** Native desktop input for the Clips acceptance test. Coordinates use desktop logical pixels. */
public class ClipDrag {
    /** Keep the pointer in its current button state while the desktop reports its position. */
    private static boolean aim(Robot pointer, BufferedReader input, String phase, Point point) throws Exception {
        while (true) {
            pointer.mouseMove(point.x, point.y);
            pointer.delay(180);
            System.out.println(phase);
            System.out.flush();
            String command = input.readLine();
            if ("d".equals(command)) {
                if (phase.equals("hover")) {
                    // X11 negotiates the final drop action on motion inside the target.
                    pointer.mouseMove(point.x + 1, point.y);
                    pointer.delay(65);
                    pointer.mouseMove(point.x, point.y);
                    pointer.delay(150);
                }
                return true;
            }
            if (command == null || "c".equals(command)) return false;
            if (phase.equals("source") && "s".equals(command)) {
                // A focus transition can swallow motion. Move away before aiming again.
                pointer.mouseMove(point.x + 2, point.y + 2);
                pointer.delay(100);
                continue;
            }
            String[] coordinates = command.split(" ");
            Point previous = new Point(point);
            point.setLocation(Integer.parseInt(coordinates[0]), Integer.parseInt(coordinates[1]));
            // Moving through the target gives the native drag session time to accept the handoff.
            int steps = Math.max(3, (int) Math.ceil(previous.distance(point) / 4));
            for (int n = 1; n <= steps; n++) {
                pointer.mouseMove(previous.x + (point.x - previous.x) * n / steps,
                                  previous.y + (point.y - previous.y) * n / steps);
                pointer.delay(24);
            }
        }
    }

    public static void main(String[] args) throws Exception {
        Point start = new Point(Integer.parseInt(args[0]), Integer.parseInt(args[1]));
        Point end = new Point(Integer.parseInt(args[2]), Integer.parseInt(args[3]));
        boolean copy = args[4].equals("copy");
        int modifier = System.getProperty("os.name").startsWith("Mac") ? KeyEvent.VK_ALT : KeyEvent.VK_CONTROL;
        Robot pointer = new Robot();
        BufferedReader input = new BufferedReader(new InputStreamReader(System.in));
        try {
            System.out.println("ready");
            System.out.flush();
            if (!"s".equals(input.readLine())) return;
            pointer.mouseMove(start.x + 2, start.y + 2);
            pointer.delay(100);
            if (!aim(pointer, input, "source", start)) return;
            if (copy) {
                pointer.keyPress(modifier);
                pointer.delay(100);
            }
            pointer.mousePress(InputEvent.BUTTON1_DOWN_MASK);
            pointer.delay(100);
            // Cross the native drag threshold inside the source before travelling to another window.
            pointer.mouseMove(start.x + 6, start.y);
            pointer.delay(80);
            int steps = Math.max(20, (int) start.distance(end) / 8);
            for (int n = 1; n <= steps; n++) {
                pointer.mouseMove(start.x + 6 + (end.x - start.x - 6) * n / steps,
                                  start.y + (end.y - start.y) * n / steps);
                pointer.delay(12);
            }
            // A closed pipe is cancellation, including when the JS assertion failed.
            if (!aim(pointer, input, "hover", end)) {
                pointer.keyPress(KeyEvent.VK_ESCAPE);
                pointer.keyRelease(KeyEvent.VK_ESCAPE);
            }
        } finally {
            pointer.mouseRelease(InputEvent.BUTTON1_DOWN_MASK);
            if (copy) {
                pointer.delay(220);
                pointer.keyRelease(modifier);
            }
        }
    }
}
