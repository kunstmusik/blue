from pathlib import Path
import ctypes as c
import hashlib
import struct
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
FRAMES, KSMPS = 1536, 16
SHOWN_FRAME = 384
COMPILE_FRAME = 352
NEW_EFFECT = """
opcode Cross, aa, aa
  aLeft, aRight xin
  xout aLeft + aRight * 0.5, aRight - aLeft * 0.25
endop
"""
REINIT = """
  igoto MixerStart
  kgoto MixerStart
ColdInit:
  SNewName sprintf "%s", "Cross"
  objects[SLOT] create opcoderef(SNewName)
  aNewLeft, aNewRight init objects[SLOT], aLeft, aRight
  rireturn
MixerStart:
  kInstalled init 0
  if gkEdit == 1 && kInstalled == 0 then
    reinit ColdInit
    kInstalled = 1
  endif
"""

def make_fixture(scratch, name, slot, fresh=False, init_only=False):
    source = (ROOT / "objects-change.csd").read_text(encoding="utf-8")
    assert source.count(NEW_EFFECT) == 1
    source = source.replace(NEW_EFFECT, "")
    full_registry = 'objects:Opcode[] = [create(opcoderef("Shape")), create(opcoderef("Echo")), create(opcoderef("Cross")), create(opcoderef("Echo"))]'
    if fresh:
        source = source.replace(full_registry, 'objects:Opcode[] init 4\n  objects[0] create opcoderef("Shape")\n  objects[1] create opcoderef("Echo")')
        source = source.replace("while iSlot < lenarray(objects) do", "while iSlot < 2 do")
    else:
        source = source.replace('create(opcoderef("Cross"))', 'create(opcoderef("Shape"))')
    if init_only:
        # Some stock builds copy an array initializer into its slots on every
        # performance pass. An occupied slot can revert one block after reinit.
        rows = [
            '  igoto StartupInit', '  kgoto EndStartupInit', 'StartupInit:',
            '  objects:Opcode[] init 4',
            *[f'  objects[{index}] create opcoderef("{op}")'
              for index, op in enumerate(("Shape", "Echo", "Shape", "Echo"))],
        ]
        registry = '  ' + full_registry.replace('opcoderef("Cross")', 'opcoderef("Shape")')
        assert source.count(registry) == 1
        source = source.replace(registry, "\n".join(rows))
        source = source.replace("  aLeft = gaTrackLeft", "EndStartupInit:\n  aLeft = gaTrackLeft")
    source = source.replace("  aLeft = gaTrackLeft", REINIT.replace("SLOT", str(slot)) + "\n  aLeft = gaTrackLeft")
    source = source.replace("  if gkEdit == 1 then\n    kOrder", "  if kInstalled == 1 then\n    kOrder")
    path = scratch / (name + ".csd")
    path.write_text(source, encoding="utf-8")
    assert "opcode Cross" not in source
    return path


def render(lib, path, cold=False):
    ptr, string, integer = c.c_void_p, c.c_char_p, c.c_int32
    def fn(name, result, *args):
        method = getattr(lib, "csound" + name)
        method.argtypes = args
        method.restype = result
        return method
    create = fn("Create", ptr, ptr, string)
    destroy = fn("Destroy", None, ptr)
    compile_csd = fn("CompileCSD", integer, ptr, string, integer, integer)
    compile_orc = fn("CompileOrc", integer, ptr, string, integer)
    start = fn("Start", integer, ptr)
    perform = fn("PerformKsmps", integer, ptr)
    elapsed = fn("GetCurrentTimeSamples", c.c_int64, ptr)
    spout = fn("GetSpout", c.POINTER(c.c_double), ptr)
    get_myflt_size = fn("GetSizeOfMYFLT", integer)
    assert get_myflt_size() == 8, "Use a double-precision Csound library"
    engine = create(None, None)
    try:
        assert compile_csd(engine, str(path).encode(), 0, 0) == 0, path
        assert start(engine) == 0, path
        audio = []
        for frame in range(0, FRAMES + KSMPS * 8, KSMPS):
            if cold and frame == COMPILE_FRAME:
                assert elapsed(engine) == COMPILE_FRAME
                status = compile_orc(engine, NEW_EFFECT.encode(), 0)
                assert status == 0, (path, status)
                assert elapsed(engine) == COMPILE_FRAME
            status = perform(engine)
            assert status >= 0, (path, frame, status)
            if status:
                break
            audio.extend(spout(engine)[:2*KSMPS])
        assert len(audio) == 2*FRAMES, (path, len(audio))
        return audio
    finally:
        destroy(engine)


def packed(audio):
    return struct.pack(f"<{len(audio)}d", *audio)


def report(label, expected, actual):
    index = next((index for index, (a,b) in enumerate(zip(expected, actual)) if a != b), None)
    print(f"{label}: {len(actual)//2} stereo frames, first difference={None if index is None else (index//2, 'LR'[index%2], expected[index], actual[index])}, max residual={max(abs(a-b) for a,b in zip(expected,actual))}, sha256={hashlib.sha256(packed(actual)).hexdigest()}")
    return None if index is None else index//2


def run(lib, scratch):
    expected = render(lib, ROOT / "flat-change.csd")
    without_edit = render(lib, ROOT / "flat-unchanged.csd")
    preinitialized = render(lib, ROOT / "objects-change.csd")
    fresh = render(lib, make_fixture(scratch, "cold-empty-slot", 2, fresh=True), cold=True)
    occupied = render(lib, make_fixture(scratch, "cold-occupied-slot", 2), cold=True)
    guarded = render(lib, make_fixture(scratch, "cold-guarded-occupied-slot", 2, init_only=True), cold=True)
    replaced_delay = render(lib, make_fixture(scratch, "replace-delay-slot", 1), cold=True)

    assert report("preinitialized objects vs flat edit", expected, preinitialized) is None
    assert report("cold insert into empty slot vs flat edit", expected, fresh) is None
    assert report("init-only occupied slot vs flat edit", expected, guarded) is None
    assert packed(expected) == packed(fresh) == packed(preinitialized)
    assert report("omit edit vs flat edit", expected, without_edit) == SHOWN_FRAME
    assert report("replace ringing delay vs flat edit", expected, replaced_delay) == SHOWN_FRAME
    # This case varies by Csound build. The observed result documents the slot reuse risk.
    report("cold insert into occupied slot vs flat edit", expected, occupied)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python3 cold_probe.py <Csound 7 shared library>")
    with tempfile.TemporaryDirectory(prefix="blue-cold-effect-") as temporary:
        run(c.CDLL(sys.argv[1]), Path(temporary))
