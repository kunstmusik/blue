"""Developer-only macOS paint trace. Run from apps/blue-gpui with cached dependencies."""
import argparse
import csv
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import tomllib

APP = Path(__file__).resolve().parents[1]
ARCHIVES = {
    "gpui": "92c8921628e3982138048a3f759d156040a440ca299c99977a8472e4c311035c",
    "gpui_platform_apple": "40c66e5c761edd470af0006b280667165bc660767e4baf1f426eed6315ee7c52",
}


def extract(cache, lock, destination, name):
    version = "0.3.0"
    archive = f"{name}-{version}"
    checksum = ARCHIVES[name]
    entries = [p for p in lock["package"] if p["name"] == name]
    if len(entries) != 1 or entries[0]["version"] != version or entries[0].get("checksum") != checksum:
        raise ValueError(f"Review instrumentation before changing {archive}")
    for path in cache.glob(f"*/{archive}.crate"):
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() == checksum:
            with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
                tar.extractall(destination, filter="data")
            return destination / archive
    raise ValueError(f"Missing or modified Cargo archive for {archive}")


def insert(path, anchor, block):
    source = path.read_text()
    if source.count(anchor) != 1:
        raise ValueError(f"Review changed paint site in {path.name}")
    path.write_text(source.replace(anchor, "// Blue local diagnostic only\n" + block + "\n" + anchor))


def instrument(temp, app=APP):
    cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    lock = tomllib.loads((app / "Cargo.lock").read_text())
    gpui, apple = [extract(cache, lock, temp, name) for name in ARCHIVES]
    # Use Apple font-kit's actual selected face, including CoreText fallback runs.
    insert(apple / "src/text_system.rs", "font_kit_metrics_to_metrics(self.0.read()", r"""
        {
            let fonts = self.0.read();
            let face = &fonts.fonts[font_id.0];
            println!("BLUE-FACE\t{}\t{}\t{}", font_id.0,
                face.postscript_name().unwrap_or_default().escape_default(),
                face.properties().weight.0);
        }
""")
    # TextLayout supplies the inherited request and the final prepaint bounds.
    # Drawn labels bypass it, so those fields stay empty for direct paint.
    labels = gpui / "src/elements/text.rs"
    insert(labels, "for line in &element_state.lines {\n            if matches!(pass,", r"""
        let rem = window.rem_size();
        let requested = text_style.font_size.to_pixels(rem);
        println!("BLUE-BOX\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:08x}",
            f32::from(bounds.origin.x), f32::from(bounds.origin.y),
            f32::from(bounds.size.width), f32::from(bounds.size.height),
            text_style.font_family.as_ref().escape_default(), text_style.font_weight.0,
            f32::from(requested),
            f32::from(text_style.line_height.to_pixels(requested.into(), rem)),
            u32::from(crate::Rgba::from(text_style.color)));
""")
    insert(labels, "Ok(())\n    }\n\n    /// Get the byte index into the input of the pixel position.",
           'println!("BLUE-BOX-END");')
    # One sample at each new attempted run, wrap or color. No strings, glyphs or IDs
    # identifying document contents are passed to the reporter.
    lines = gpui / "src/text_system/line.rs"
    insert(lines, "let mut first_glyph_x = origin.x;", "let mut previous_blue_run = None;")
    insert(lines, "let vertical_offset = point(px(0.0), glyph.position.y);", r"""
        let rgba = u32::from(crate::Rgba::from(color));
        let key = (run_ix, glyph_origin.y, rgba);
        if previous_blue_run != Some(key) {
            previous_blue_run = Some(key);
            println!("BLUE-RUN\t{}\t{}\t{}\t{}\t{}\t{:08x}",
                f32::from(glyph_origin.x), f32::from(glyph_origin.y),
                f32::from(layout.font_size), f32::from(line_height), run.font_id.0, rgba);
        }
""")
    return gpui, apple


# Candidate metrics, not evidence that the role is semantically correct.
ROLES = {
    26: ("Large Title", 32, {400, 700}),
    17: ("Title 2", 22, {400, 700}),
    15: ("Title 3", 20, {400, 600}),
    13: ("Body", 16, {400, 600, 700}),
    12: ("Callout", 15, {400, 600}),
    11: ("Subheadline", 14, {400, 600}),
}


def candidate(size, height, weight, zoom, density):
    logical = size / zoom
    if round(logical) not in ROLES or abs(logical - round(logical)) > 0.01:
        return "review-size"
    role, line, allowed = ROLES[round(logical)]
    if abs(height - line * zoom) * density > 0.501:
        return "review-line"
    if weight is None:
        return "unverified-face"
    if round(weight) not in allowed:
        return "review-weight"
    return "Headline" if role == "Body" and round(weight) == 700 else role


def parse(stream):
    traces, faces = {}, {}
    active = None
    box = None
    for line in stream:
        tag, *data = line.rstrip("\n").split("\t")
        if tag == "BLUE-SCENARIO":
            faces.clear()
        elif tag == "BLUE-FACE":
            key, name, weight = data
            faces[key] = (name, weight)
        elif tag == "BLUE-BEGIN":
            route = tuple(data)
            if active is not None or route in traces:
                raise ValueError(f"Duplicate or overlapping draw {route}")
            active = traces[route] = []
            box = None
        elif tag == "BLUE-END":
            active = None
        elif active is not None:
            if tag == "BLUE-BOX":
                box = data
            elif tag == "BLUE-BOX-END":
                box = None
            elif tag == "BLUE-RUN":
                x, y, size, height, font_id, color = data
                face, weight = faces.get(font_id, ("", ""))
                active.append([x, y, size, height, color, face, weight, *(box or [""] * 9)])
    if active is not None:
        raise ValueError("Incomplete draw")
    return traces


def write_report(output, traces):
    with (output / "capture.tsv").open() as manifest:
        visits = list(csv.DictReader(manifest, delimiter="\t"))
    missing = []
    rows = []
    for visit in visits:
        key = visit["scenario"], visit["panel"]
        zoom = float(visit["zoom_percent"]) / 100
        density = float(visit["scale"])
        runs = traces.pop(key, [])
        if not runs:
            missing.append("/".join(key))
        for run in runs:
            x, y = float(run[0]), float(run[1])
            inside = 0 <= x < float(visit["width"]) and 0 <= y < float(visit["height"])
            # A run can start outside the viewport and continue into it.
            # Neither origin proves coverage after clipping and compositing.
            origin = "inside" if inside else "outside"
            role = candidate(float(run[2]), float(run[3]), float(run[6]) if run[6] else None, zoom, density)
            rows.append(["macOS", *key, visit["route"], zoom, density, role, *run, origin, "unverified"])
    if missing or traces or not rows:
        raise ValueError(f"Missing paint attempts for routes {missing}, unmatched draws {list(traces)}")
    with (output / "runs.tsv").open("x", newline="") as report:
        writer = csv.writer(report, delimiter="\t")
        writer.writerow("platform scenario surface state zoom density candidate x y size line rgba face weight left top width height inherited_family inherited_weight inherited_size inherited_line inherited_rgba origin_in_viewport pixel_visibility".split())
        writer.writerows(rows)
    review = sum(row[6].startswith(("review-", "unverified-")) for row in rows)
    print(f"{len(visits)} captures, {len(rows)} paint attempts, {review} for review")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="existing absolute empty directory")
    output = parser.parse_args().output
    if sys.platform != "darwin" or not output.is_absolute() or output.is_symlink() or not output.is_dir() or any(output.iterdir()):
        parser.error("Requires macOS and an existing absolute empty non-symlink directory")
    with tempfile.TemporaryDirectory(prefix="blue-type-") as directory:
        temp = Path(directory)
        gpui, apple = instrument(temp)
        target = temp / "target"
        # Cargo's paths override leaves both the original lock and registry untouched.
        paths = json.dumps([str(gpui), str(apple)])
        subprocess.run(["cargo", "build", "--frozen", "--features", "visual-audit",
                        "--target-dir", target, "--config", f"paths={paths}"], cwd=APP, check=True)
        home = temp / "home"
        home.mkdir()
        with subprocess.Popen([target / "debug/Blue", "--typography-audit", output],
                              cwd=APP, stdout=subprocess.PIPE, text=True,
                              env={**os.environ, "HOME": str(home)}) as process:
            try:
                traces = parse(process.stdout)
            except Exception:
                process.kill()
                raise
            if process.wait() != 0:
                raise SystemExit("Typography capture failed")
        write_report(output, traces)


if __name__ == "__main__":
    main()
