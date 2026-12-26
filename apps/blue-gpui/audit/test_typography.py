"""No GUI or Cargo build needed. Run with python3 -B -m unittest discover -s audit."""
import csv
import io
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from typography import ARCHIVES, candidate, extract, parse, write_report

TRACE = """BLUE-SCENARIO	wide-100
BLUE-FACE	7	Roboto-Regular	400
BLUE-BEGIN	wide-100	Popup
BLUE-BOX	1	2	80	16	Roboto	400	13	16	ffffffff
BLUE-RUN	1	2	13	16	7	ffffffff
BLUE-BOX-END
BLUE-RUN	0	20	12	15	3	ffffffff
BLUE-END
"""


class AuditTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.output = Path(temp.name)
        self.manifest = self.output / "capture.tsv"
        self.manifest.write_text(
            "scenario\tpanel\troute\tzoom_percent\tscale\twidth\theight\n"
            "wide-100\tPopup\toutput-dock-menu\t100\t2\t1200\t768\n"
        )

    def test_missing_visit_is_named(self):
        with self.assertRaisesRegex(ValueError, "wide-100/Popup"):
            write_report(self.output, {})
        self.assertFalse((self.output / "runs.tsv").exists())

    def test_incomplete_duplicate_or_unmatched_draw(self):
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            parse(io.StringIO(TRACE.removesuffix("BLUE-END\n")))
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            parse(io.StringIO(TRACE * 2))
        with self.assertRaisesRegex(ValueError, "Other"):
            write_report(self.output, parse(io.StringIO(TRACE.replace("Popup", "Other"))))

    def test_direct_labels_never_inherit_the_last_box_or_unknown_face(self):
        write_report(self.output, parse(io.StringIO(TRACE)))
        with (self.output / "runs.tsv").open() as report:
            label, direct = csv.DictReader(report, delimiter="\t")
        self.assertEqual(label["candidate"], "Body")
        self.assertEqual(label["face"], "Roboto-Regular")
        self.assertEqual(label["inherited_size"], "13")
        self.assertEqual(direct["candidate"], "unverified-face")
        self.assertEqual(direct["inherited_size"], "")
        self.assertEqual(direct["face"], "")

    def test_inherited_request_and_native_face_are_independent(self):
        fallback = TRACE.replace("Roboto-Regular", "OtherFont").replace("13\t16\t7", "14\t16\t7")
        write_report(self.output, parse(io.StringIO(fallback)))
        with (self.output / "runs.tsv").open() as report:
            label = next(csv.DictReader(report, delimiter="\t"))
        self.assertEqual(label["candidate"], "review-size")
        self.assertEqual(label["inherited_family"], "Roboto")
        self.assertEqual(label["face"], "OtherFont")

    def test_origin_and_final_visibility_are_separate(self):
        clipped = TRACE.replace("BLUE-RUN\t0\t20", "BLUE-RUN\t1200\t20")
        write_report(self.output, parse(io.StringIO(clipped)))
        with (self.output / "runs.tsv").open() as report:
            inside, outside = csv.DictReader(report, delimiter="\t")
        self.assertEqual(inside["origin_in_viewport"], "inside")
        self.assertEqual(outside["origin_in_viewport"], "outside")
        self.assertEqual(inside["pixel_visibility"], "unverified")
        self.assertEqual(outside["pixel_visibility"], "unverified")

    def test_half_zoom_sample_and_density_rounding(self):
        self.assertEqual(candidate(6, 7, 400, .5, 1), "Callout")
        self.assertEqual(candidate(6, 7, 400, .5, 2), "review-line")
        self.assertEqual(candidate(6, 7.5, 400, .5, 2), "Callout")
        self.assertEqual(candidate(6, 7.5, 700, .5, 2), "review-weight")
        self.assertEqual(candidate(39, 48, 700, 3, 2), "Headline")

    def test_modified_cache_and_changed_lock_fail_before_extraction(self):
        archive = self.output / "cache/gpui-0.3.0.crate"
        archive.parent.mkdir()
        archive.write_bytes(b"changed")
        package = {"name": "gpui", "version": "0.3.0", "checksum": ARCHIVES["gpui"]}
        with self.assertRaisesRegex(ValueError, "Missing or modified"):
            extract(self.output, {"package": [package]}, self.output, "gpui")
        package["version"] = "0.3.1"
        with self.assertRaisesRegex(ValueError, "Review instrumentation"):
            extract(self.output, {"package": [package]}, self.output, "gpui")
