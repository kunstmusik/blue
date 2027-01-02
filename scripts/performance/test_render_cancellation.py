"""Validate cancellation evidence without starting a renderer."""

from pathlib import Path
import runpy
import unittest

driver = runpy.run_path(str(Path(__file__).with_name("render-cancellation.py")))
validate = driver["validate"]


def series(name):
    for i, (phase, pair) in enumerate(driver["PAIRS"]):
        prefix = f"{phase},{pair}"
        if name != "and_render":
            yield f"exchange-threshold,{prefix},2,200000,240000,320000,3,5,10"
            if name in driver["DISPATCH"]:
                yield f"exchange-dispatch,{prefix},3,3,3,4,4,6"
            release = "4" if name == "prelocated_64" or name in driver["DISPATCH"] else ""
            yield f"exchange-retirement,{prefix},{release},9,8,false"
        frames = 192001 if name == "at_progress" else 192064
        duration = 100_000 + i
        published = 12 + duration
        speed = frames / 48_000 * 1_000_000 / duration
        yield (f"exchange-{driver['TRIALS'][name]},{prefix},1,2,5,6,10,5,12,"
               f"{published},{published + 1},{duration},{frames},{speed}")


class CancellationEvidence(unittest.TestCase):
    def test_each_dispatch_needs_ordered_stages_and_matching_release(self):
        for name in ("both_64", "before_64", "between_64", "neither_64", "batched_64"):
            result = f"test {driver['test_name'](name)} ... ok"
            samples = "\n".join(series(name))
            first = "exchange-dispatch,warmup,0,3,3,3,4,4,6"
            for replacement in ("", first + "\n" + first, first[:-2],
                                first.replace("3,3,3", "2,3,3"),
                                first.replace("3,3,3", "3,4,3"),
                                first.replace("4,4,6", "4,5,6"),
                                first.replace("4,4,6", "4,4,4"),
                                first.replace("4,4,6", "4,4,7")):
                with self.subTest(name=name, replacement=replacement), self.assertRaises(ValueError):
                    validate(name, result, samples.replace(first, replacement))

    def test_all_series_and_missing_observation(self):
        for name in driver["TRIALS"]:
            result = f"test {driver['test_name'](name)} ... ok"
            samples = "\n".join(series(name))
            validate(name, result, samples)
            validate(name, result, samples.replace(",9,8,false", ",,8,false"))

    def test_rejects_invalid_retry_throughput(self):
        for name in ("and_render", "at_progress"):
            result = f"test {driver['test_name'](name)} ... ok"
            rows = list(series(name))
            tag = f"exchange-{driver['TRIALS'][name]},measured,4,"
            record = next(row for row in rows if row.startswith(tag))
            prefix, speed = record.rsplit(",", 1)
            for invalid in ("", "fast", "nan", "inf", "-inf", "1e400", "0",
                            f"-{speed}", str(float(speed) * 1.000001)):
                with self.subTest(name=name, speed=invalid):
                    samples = "\n".join(rows).replace(record, f"{prefix},{invalid}", 1)
                    with self.assertRaisesRegex(ValueError, "Invalid retry throughput at pair 4"):
                        validate(name, result, samples)

    def test_rejects_zero_retry_duration(self):
        name = "and_render"
        result = f"test {driver['test_name'](name)} ... ok"
        samples = "\n".join(series(name)).replace(",12,100012,100013,100000,",
                                                   ",12,12,100013,0,", 1)
        with self.assertRaisesRegex(ValueError, "Invalid retry or timestamps at pair 0"):
            validate(name, result, samples)

    def test_rejects_partial_or_contradictory_evidence(self):
        name = "prelocated_64"
        result = f"test {driver['test_name'](name)} ... ok"
        samples = "\n".join(series(name))
        for invalid in [
            samples.replace("320000", "4001333", 1),
            samples.replace(",4,9,8,false", ",4,9,3,false", 1),
            samples.replace(",4,9,8,false", "", 1),
            samples.replace("192064", "192001", 1),
            samples.replace("measured,4", "measured,3", 1),
            samples + "\nexchange-missed,warmup,1,end-observed",
        ]:
            with self.assertRaises(ValueError):
                validate(name, result, invalid)
        with self.assertRaises(ValueError):
            validate(name, "running 0 tests", samples)


if __name__ == "__main__":
    unittest.main()
