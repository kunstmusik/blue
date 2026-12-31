"""Build a self-contained visual review from two completed desktop audits."""
import argparse
import base64
import csv
import hashlib
from pathlib import Path
import re
import struct
import zlib

PROPERTIES = Path(__file__).resolve().parents[3] / "rust/fixtures/properties-audit.blue"

# GPUI panel and route, reference panel, fixture and review focus.
CASES = {
    "dialogs": [
        ("Ruler", "sine-ruler", "Ruler",
         "Sine Ruler Configuration, secondary off. Compare title, format, unchecked state and footer."),
        ("Tempo", "tempo-105", "Tempo",
         "Edit Tempo Map with a focused, uncommitted 105 BPM. Check field, heading and actions."),
        ("Meter", "meter-9-8", "Meter",
         "Edit Time Signature Map with a focused 9/8 draft in the first measure."),
        ("Keep", "tempo-discard", "Closed",
         "After Cancel on the same draft. GPUI protects the edit with Keep Editing focused. "
         "Electron closes immediately."),
        ("Color", "tab-orange", "Color",
         "Color #467db6, second preset after Tab. Compare focus against the orange fill. "
         "The GPUI study mounts the picker in a test frame. Compare only its contents."),
    ],
    "restore": [
        ("Restored", "invalid-panel-layout", "Restored",
         "Malformed saved layout with the Sine project. Check the default Score and the GPUI restore notice."),
    ],
    "line-focus": [
        ("Line", "tab-pan", "Line",
         "Tab from the gain maximum to pan. Check focus separately from row selection."),
    ],
    "panels": [
        ("SoundFontViewerTopComponent", "action", "SoundFont",
         "Check drop hint wrapping and Choose file."),
        ("UndoHistoryTopComponent", "action", "History",
         "Empty history with Undo and Redo disabled."),
        ("MidiInputPanelTopComponent", "action", "Midi",
         "Check Key and Velocity selectors at the trailing edge."),
        ("JythonConsoleTopComponent", "action", "Console",
         "Python prompt, no interpreter connected in Chromium."),
        ("ClipsTopComponent", "action", "Clips",
         "Compare Create Scene and compact actions."),
        ("OrchestraTopComponent", "cmd-2", "Orchestra",
         "One Sine instrument. Check count and Add."),
    ],
    "boundaries": [
        ("ScoreTopComponent", "cmd-1", "Score",
         "Sine Phrase on Layer 1 from beat 0 to 2. Check Use Tempo, the splitter and quiet layer actions."),
        ("BlueLiveTopComponent", "cmd-8", "BlueLive",
         "Live Space with Tempo 60, repeat interval 4, audio off and eight empty cells. "
         "Check input and Repeat outlines, disabled triggers and the wrapped status."),
    ],
    "converter": [
        ("Dialog", "converter", "Dialog",
         "Empty FTable Converter. Check title, placeholder code, Convert and Close. "
         "GPUI scrolls at high zoom. Chromium models zoom through viewport and raster density. "
         "The 650-unit reference at 300% rounds up to 217 CSS pixels (651 units)."),
    ],
    "properties": [
        ("Properties", "project-information", "Properties",
         "Night Signals by Blue Studio, with two paragraphs of Notes. Check wrapping and field insets. "
         "GPUI uses a read-only preview until editing to preserve the full text."),
        ("Realtime", "realtime-render", "Realtime",
         "Night Signals, Realtime Render with -m0 and -d on separate lines. Check field alignment and outlines. "
         "GPUI stacks navigation below 768 units to retain usable field widths."),
    ],
    "project-defaults": [
        ("Defaults", "project-defaults", "Defaults",
         "Project Defaults with secondary ruler and snap off. Check disabled labels and values."),
        ("Enabled", "project-defaults", "Enabled",
         "Both options on. Check readable selections and Apply emphasis. GPUI retains Kit controls."),
    ],
    "permissions": [
        ("Properties", "project-properties-display-rows", "Properties",
         "Sine Project Information. Check the shared fields and GPUI’s four display-only "
         "Withdraw rows. Electron leaves this space for Notes."),
        ("Scripts", "settings-display-rows", None,
         "Settings with four synthetic Withdraw rows. Inspect labels and alignment."),
        ("JavaScript", "permission-prompt", None,
         "Check the isolated interpreter warning and the initial Don't Allow choice."),
        ("External", "permission-prompt", None,
         "Check the account warning, example-score $infile and all three actions."),
        ("Clojure", "permission-prompt", None,
         "Check the Java warning, both repository names, org.clojure/data.json 2.5.1 and actions."),
    ],
    "midi": [
        ("MidiTrack", "settings-midi", "Midi",
         "MIDI settings. Check selector alignment. GPUI exposes the import group here, "
         "while Electron uses Project Defaults."),
        ("ImportTrack", "midi-preview", "Import",
         "Duet with two channels. Check disclosure icons and dialog actions. "
         "GPUI shows the underlying project. Electron isolates the import dialog."),
        ("InvalidInstrument", "midi-zero-instrument", "InvalidInstrument",
         "After Import with instrument ID 0 on stream 0:0. Check the inline error, "
         "retained values, full note templates and buttons."),
    ],
    "scripts": [
        (language, "source", language,
         f"Unfocused 500-unit {language} editor with café, 42 and 音. "
         "GPUI retains its editor theme and indent guides. Check line numbers and fallback.")
        for language in ("JavaScript", "Python")
    ],
    "clips": [
        (panel, f"controlled-loop-{pitch}", panel,
         f"Verse on Lead at half progress, Loop {pitch}. Simulated playback. "
         "Compare the launcher inside GPUI’s workbench with the isolated reference panel.")
        for panel, pitch in (("Playing", 440), ("Edited", 880))
    ],
    "csound": [
        ("Completion", "osc", "Completion", "Completion for osc. Check oscili and list clipping."),
        ("Help", "oscili", "Help",
         "Help for oscili. GPUI uses a hover popover for inline reference. "
         "Electron opens a dialog from the editor menu."),
    ],
}


def manifest(directory):
    rows = {}
    with (directory / "capture.tsv").open(encoding="utf-8", newline="") as source:
        for row in csv.DictReader(source, delimiter="\t"):
            key = row["scenario"], row["panel"]
            if key in rows:
                raise ValueError(f"Duplicate capture {directory}/{key}")
            rows[key] = row
    return rows


def inspect_png(path, width, height):
    """Check the two harnesses' non-interlaced 8-bit PNGs without an imaging dependency."""
    if path.stat().st_size > 32 * 1024 * 1024:
        raise ValueError(f"Oversized PNG {path}")
    data = path.read_bytes()
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError(f"Invalid PNG {path}")
    offset, compressed, channels = 8, bytearray(), None
    while True:
        size, kind = struct.unpack_from(">I4s", data, offset)
        end = offset + 8 + size
        if zlib.crc32(data[offset + 4:end]) != struct.unpack_from(">I", data, end)[0]:
            raise ValueError(f"Bad PNG checksum {path}")
        payload = data[offset + 8:end]
        if kind == b"IHDR":
            w, h, bits, color, compression, method, interlace = struct.unpack(">IIBBBBB", payload)
            if (offset, w, h, bits, compression, method, interlace) != (8, width, height, 8, 0, 0, 0):
                raise ValueError(f"Unexpected PNG dimensions or format {path}")
            channels = {2: 3, 6: 4}.get(color)
        elif kind == b"IDAT":
            compressed.extend(payload)
        elif kind == b"IEND":
            if not channels or size or end + 4 != len(data):
                raise ValueError(f"Invalid PNG structure {path}")
            break
        offset = end + 4

    stride = width * channels + 1
    stream = zlib.decompressobj()
    raw = stream.decompress(compressed, height * stride + 1)
    if len(raw) != height * stride or not stream.eof or stream.unused_data:
        raise ValueError(f"Incomplete or oversized PNG pixels {path}")
    # Flat rows have constant residuals after the first pixel under every PNG filter.
    # Require horizontal detail on several scanlines. This cannot identify the UI state.
    detail = 0
    for start in range(0, len(raw), stride):
        if raw[start] > 4:
            raise ValueError(f"Invalid PNG filter {path}")
        row = raw[start + 1 + channels:start + stride]
        if row != row[:channels] * (width - 1):
            detail += 1
    if detail < 8:
        raise ValueError(f"Blank or insufficient detail {path}")
    return data


def report(gpui, electron, case, gpui_revision, electron_revision, platform):
    for revision in (gpui_revision, electron_revision):
        if not re.fullmatch("[0-9a-f]{7,40}", revision):
            raise ValueError("Expected a Git revision in hexadecimal")
    if platform != "macOS":
        raise ValueError("Only the macOS offscreen harness is supported")
    sources = [("gpui", gpui, manifest(gpui)), ("electron", electron, manifest(electron))]
    source = {
        "properties": PROPERTIES,
        "permissions": PROPERTIES.with_name("sine.blue"),
        "dialogs": PROPERTIES.with_name("sine.blue"),
        "panels": PROPERTIES.with_name("sine.blue"),
        "boundaries": PROPERTIES.with_name("sine.blue"),
        "restore": PROPERTIES.with_name("sine.blue"),
        "line-focus": Path(__file__).with_name("line-focus.blue"),
    }.get(case)
    fixture = hashlib.sha256(source.read_bytes()).hexdigest() if source else "-"
    sections = []
    seen = set()
    scale = None
    small = (690, 780) if case == "properties" else (900, 768)
    scenarios = [("wide", 1200, 900, 100), ("small", *small, 100)]
    if case in ("boundaries", "dialogs", "panels", "restore", "line-focus"):
        scenarios = [("wide", 1200, 768, 100), ("small", 900, 650, 120)]
    if case == "dialogs":
        scenarios.append(("small-100", 900, 650, 100))
    if case == "converter":
        scenarios = [(f"{size}-{zoom}", width, height, zoom)
                     for size, width, height in (("wide", 1200, 768), ("small", 900, 650))
                     for zoom in (50, 100, 200, 300)]
    for size, width, height, zoom in scenarios:
        for panel, route, reference, focus in CASES[case]:
            images = []
            for (app, directory, rows), name in zip(sources, (panel, reference)):
                if name is None:
                    focus = "GPUI only. No corresponding historical renderer surface. " + focus
                    continue
                path = directory / f"{app}-{size}" / (name + ".png")
                row = rows.get((size, name))
                if not row or row["route"] != (route if app == "gpui" else "renderer"):
                    raise ValueError(f"Missing or unexpected capture route {path}")
                if row.get("fixture_sha256") != (fixture if reference else "-"):
                    raise ValueError(f"Fixture SHA-256 mismatch {path}")
                density = float(row["scale"])
                if density not in (1, 2) or (scale is not None and scale != density):
                    raise ValueError(f"Display scale mismatch {path}")
                scale = int(density)
                raster_height = height * scale
                if app == "electron":
                    # Chromium uses whole CSS pixels, then rounds to physical pixels.
                    css_height = (height * 100 + zoom - 1) // zoom
                    raster_height = round(css_height * zoom * scale / 100)
                dimensions = ("width", "height", "zoom_percent", "png_width", "png_height")
                if tuple(float(row[key]) for key in dimensions) != (
                    width, height, zoom, width * scale, raster_height
                ):
                    raise ValueError(f"Viewport, zoom or pixel size mismatch {path}")
                data = inspect_png(path, width * scale, raster_height)
                digest = hashlib.sha256(data).hexdigest()
                if row.get("sha256") != digest:
                    raise ValueError(f"Screenshot SHA-256 mismatch {path}")
                if digest in seen:
                    raise ValueError(f"Repeated screenshot {path}")
                seen.add(digest)
                encoded = base64.b64encode(data).decode("ascii")
                images.append(f'<figure><figcaption>{app}/{name} · SHA-256 {digest}</figcaption>'
                              f'<img alt="{app} {name}" src="data:image/png;base64,{encoded}"></figure>')
            sections.append(f'<section><h2>{panel} · {size} · {width} × {height} · {zoom}% · {scale}×</h2>'
                            f'<p>{focus}</p><div>{"".join(images)}</div></section>')
    return f"""<!doctype html><meta charset="utf-8"><title>Blue visual review · {case}</title>
<style>
body {{ background:#18191d; color:#eee; font:16px system-ui; margin:2em }}
div {{ display:flex; gap:12px; overflow:auto }} figure {{ min-width:0; margin:0; flex:1 }}
figcaption {{ font:12px monospace; overflow-wrap:anywhere; margin-bottom:8px }}
img {{ display:block; width:100% }}
#native:checked ~ section figure {{ flex:none }}
#native:checked ~ section img {{ width:auto }}
#diff:checked ~ section div {{ display:grid; isolation:isolate }}
#diff:checked ~ section figure {{ grid-area:1/1 }}
#diff:checked ~ section figure + figure {{ mix-blend-mode:difference }}
#diff:checked ~ section figcaption {{ display:none }}
</style>
<h1>Blue visual review · {case}</h1>
<p>{platform} · Dark · zoom per pair. Left GPUI {gpui_revision}, native offscreen rendering.
Right historical Electron {electron_revision}, isolated Chromium renderer with simulated display scale.</p>
<p>Shared fixture SHA-256 for paired views {fixture}</p>
<p>Inspect each state, clipping, contrast, typography and controls. Differences below guide review.
No automatic parity, physical input or native Electron window verdict.</p>
<input type="checkbox" id="native"><label for="native">Full image size</label>
<input type="checkbox" id="diff"><label for="diff">Difference overlay</label>
""" + "\n".join(sections)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("gpui", type=Path)
    parser.add_argument("electron", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--case", choices=CASES, default="properties")
    parser.add_argument("--gpui-revision", required=True)
    parser.add_argument("--electron-revision", required=True)
    parser.add_argument("--platform", choices=["macOS"], required=True)
    args = vars(parser.parse_args())
    output = args.pop("output")
    try:
        html = report(**args)
        with output.open("x", encoding="utf-8") as target:
            target.write(html)
    except (KeyError, TypeError, ValueError, OSError, struct.error, zlib.error) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
