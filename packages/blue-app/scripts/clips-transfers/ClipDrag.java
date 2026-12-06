import java.awt.BorderLayout;
import java.awt.Color;
import java.awt.Point;
import java.awt.Robot;
import java.awt.datatransfer.DataFlavor;
import java.awt.datatransfer.Transferable;
import java.awt.datatransfer.UnsupportedFlavorException;
import java.awt.event.InputEvent;
import java.awt.event.KeyEvent;
import java.awt.event.MouseEvent;
import java.io.File;
import java.util.List;
import javax.swing.JFrame;
import javax.swing.JLabel;
import javax.swing.SwingConstants;
import javax.swing.SwingUtilities;
import javax.swing.TransferHandler;
import javax.swing.event.MouseInputAdapter;

/** Native desktop input for the Clips acceptance test. Coordinates use desktop logical pixels. */
public class ClipDrag {
    private static JFrame fileWindow;

    private static void showFile(Point start, File file) {
        JLabel label = new JLabel(file.getName(), SwingConstants.CENTER);
        label.setOpaque(true);
        label.setBackground(Color.WHITE);
        label.setTransferHandler(new TransferHandler() {
            @Override public int getSourceActions(javax.swing.JComponent c) { return COPY; }
            @Override protected Transferable createTransferable(javax.swing.JComponent c) {
                return new Transferable() {
                    public DataFlavor[] getTransferDataFlavors() {
                        return new DataFlavor[] {DataFlavor.javaFileListFlavor};
                    }
                    public boolean isDataFlavorSupported(DataFlavor flavor) {
                        return DataFlavor.javaFileListFlavor.equals(flavor);
                    }
                    public Object getTransferData(DataFlavor flavor) throws UnsupportedFlavorException {
                        if (!isDataFlavorSupported(flavor)) throw new UnsupportedFlavorException(flavor);
                        return List.of(file);
                    }
                };
            }
        });
        label.addMouseMotionListener(new MouseInputAdapter() {
            @Override public void mouseDragged(MouseEvent e) {
                label.getTransferHandler().exportAsDrag(label, e, TransferHandler.COPY);
            }
        });
        fileWindow = new JFrame("Clips acceptance file");
        fileWindow.setUndecorated(true);
        fileWindow.getContentPane().add(label, BorderLayout.CENTER);
        fileWindow.setBounds(start.x - 60, start.y - 18, 120, 36);
        fileWindow.setAlwaysOnTop(true);
        fileWindow.setVisible(true);
    }

    public static void main(String[] args) throws Exception {
        if (args[0].equals("point")) {
            Robot pointer = new Robot();
            int x = Integer.parseInt(args[1]);
            int y = Integer.parseInt(args[2]);
            pointer.mouseMove(x + 3, y + 3);
            pointer.delay(100);
            pointer.mouseMove(x, y);
            pointer.delay(160);
            return;
        }
        Point start = new Point(Integer.parseInt(args[0]), Integer.parseInt(args[1]));
        Point end = new Point(Integer.parseInt(args[2]), Integer.parseInt(args[3]));
        boolean copy = args[4].equals("copy");
        int modifier = System.getProperty("os.name").startsWith("Mac") ? KeyEvent.VK_ALT : KeyEvent.VK_CONTROL;
        if (args.length == 6) {
            File file = new File(args[5]);
            if (!file.isFile()) throw new IllegalArgumentException("Missing acceptance audio file");
            SwingUtilities.invokeAndWait(() -> showFile(start, file));
        }
        Robot pointer = new Robot();
        try {
            System.out.println("ready");
            System.out.flush();
            if (System.in.read() != 's') return;
            pointer.mouseMove(start.x, start.y);
            pointer.delay(350);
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
            pointer.delay(120);
            System.out.println("hover");
            System.out.flush();
            // A closed pipe is cancellation, including when the JS assertion failed.
            int finish = System.in.read();
            if (finish != 'd') {
                pointer.keyPress(KeyEvent.VK_ESCAPE);
                pointer.keyRelease(KeyEvent.VK_ESCAPE);
            }
        } finally {
            pointer.mouseRelease(InputEvent.BUTTON1_DOWN_MASK);
            if (copy) {
                pointer.delay(220);
                pointer.keyRelease(modifier);
            }
            if (fileWindow != null) SwingUtilities.invokeAndWait(() -> fileWindow.dispose());
        }
    }
}
