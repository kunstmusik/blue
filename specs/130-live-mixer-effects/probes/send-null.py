"""Compare an editable stereo send with a single Disk CSD. Supply generated.csd and libcsound."""
import ctypes as c
import hashlib
import json
from pathlib import Path
import struct
import sys
import tempfile

if len(sys.argv) != 3:
    sys.exit("Usage: python3 send-null.py <generated.csd> <Csound 7 shared library>")

generated = Path(sys.argv[1]).read_text(encoding="utf-8")
lib = c.CDLL(sys.argv[2])
ptr, integer, string = c.c_void_p, c.c_int32, c.c_char_p

def api(name, result, *args):
    function = getattr(lib, "csound" + name)
    function.argtypes = args
    function.restype = result
    return function

create = api("Create", ptr, ptr, string)
destroy = api("Destroy", None, ptr)
compile_csd = api("CompileCSD", integer, ptr, string, integer, integer)
start = api("Start", integer, ptr)
step = api("PerformKsmps", integer, ptr)
spout = api("GetSpout", ptr, ptr)
option = api("SetOption", integer, ptr, string)
set_channel = api("SetControlChannel", None, ptr, string, c.c_double)
get_myflt_size = api("GetSizeOfMYFLT", integer)
assert get_myflt_size() == 8, "Use a double-precision Csound library"
blocks = {384: 1, 960: 0}
left, right = "ga_bluemix_0_0", "ga_bluemix_0_1"
buses = f"{left}, {right}"
lines = generated.splitlines()
echo_i = next(i for i,s in enumerate(lines) if s.startswith(buses+" = blueEffect0("))
shape_i = next(i for i,s in enumerate(lines) if s.startswith(buses+" = blueEffect1("))
echo, *tap, shape = lines[echo_i:shape_i+1]
assert len(tap) == 2 and all("ga_bluesub_Return_" in s and "+=" in s for s in tap)

def fixture(style, edits):
    begin = ["kPlan chnget \"fxOrder\""]
    if style == "flat":
        body = begin + ["if kPlan == 1 then", shape, "endif", echo, *tap,
                        "if kPlan == 0 then", shape, "endif"]
    else:
        owners = ['create(opcoderef("blueEffect0"))', 'create(opcoderef("blueEffect1"))']
        if style == "reset":
            owners.append(owners[0])
        body = ['effects:Opcode[] = [' + ', '.join(owners) + ']',
                'iIndex = 0', 'while iIndex < lenarray(effects) do',
                f'aUnusedL, aUnusedR init effects[iIndex], {buses}',
                'iIndex += 1', 'od', *begin, 'kFirst = kPlan',
                'kSecond = 1 - kPlan' if style != "reset" else 'kSecond = 1 + kPlan',
                f'{buses} perf effects[kFirst], {buses}']
        if style == "wrongtap":
            body += tap
        else:
            body += ["if kPlan == 0 then", *tap, "endif"]
        body += [f'{buses} perf effects[kSecond], {buses}']
        if style != "wrongtap":
            body += ["if kPlan == 1 then", *tap, "endif"]
    instrument = 'instr 4\nchnset p4, "fxOrder"\nendin\n'
    for marker in ("\tinstr BlueMixer", "\n<CsScore>\n"):
        assert generated.count(marker) == 1
    text = generated.replace("\n".join(lines[echo_i:shape_i+1]), "\n".join(body))
    text = text.replace("\tinstr BlueMixer", instrument + "\tinstr BlueMixer")
    if edits:
        events = "".join(
            f"i 4 {frame / 48000:.6f} 0.001 {order}\n" for frame, order in blocks.items()
        )
        text = text.replace("\n<CsScore>\n", "\n<CsScore>\n" + events)
    return text

def render(text, directory, filename=None, host_events=False):
    engine = create(None, None)
    try:
        assert option(engine, b"-d") == 0 and option(engine, b"-m0") == 0
        if filename:
            assert option(engine, b"--format=wav:double") == 0
            assert option(engine, ("-o" + str(directory / filename)).encode()) == 0
        else:
            assert option(engine, b"-n") == 0
        assert compile_csd(engine, text.encode(), 1, 0) == 0
        assert start(engine) == 0
        frame = 0
        chunks = []
        while True:
            if host_events and frame in blocks:
                set_channel(engine, b"fxOrder", blocks[frame])
            result = step(engine)
            if result:
                assert result > 0
                break
            chunks.append(c.string_at(spout(engine), 16*2*8))
            frame += 16
            assert frame < 48000
        return b"".join(chunks)
    finally:
        destroy(engine)

def wav_audio(path):
    data = path.read_bytes()
    assert data[:4] == b"RIFF" and data[8:12] == b"WAVE"
    offset = 12
    fmt = None
    while offset+8 <= len(data):
        kind, size = struct.unpack_from("<4sI", data, offset)
        start = offset + 8
        if kind == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", data, start)
        if kind == b"data":
            assert fmt is not None and fmt[:3] == (3,2,48000) and fmt[-1] == 64, fmt
            return data[start:start+size]
        offset = start + size + (size % 2)
    raise ValueError("No WAV data")

def difference(left, right):
    assert len(left) == len(right)
    if left == right:
        return None
    for sample, (a,b) in enumerate(zip(struct.iter_unpack("<d", left), struct.iter_unpack("<d", right))):
        if a != b:
            return {"frame":sample//2, "channel":"LR"[sample%2],"difference":a[0]-b[0]}
    raise AssertionError("non-numeric byte mismatch")

with tempfile.TemporaryDirectory(prefix="blue-send-render-") as temporary:
    scratch = Path(temporary)
    flat = fixture("flat", edits=True)
    render(flat, scratch, "performed.wav")
    reference = wav_audio(scratch / "performed.wav")
    steady = render(generated, scratch)
    static_control = render(fixture("flat", edits=False), scratch)
    static_indexed = render(fixture("indexed", edits=False), scratch)
    dynamic = render(fixture("indexed", edits=False), scratch, host_events=True)
    results = {
        "frames": len(reference) // 16,
        "original_pcm_sha256": hashlib.sha256(steady).hexdigest(),
        "edited_pcm_sha256": hashlib.sha256(reference).hexdigest(),
        "original_vs_flat_static": difference(steady, static_control),
        "original_vs_indexed_static": difference(steady, static_indexed),
        "host_vs_performed_disk": difference(reference, dynamic),
        "edits_omitted": difference(reference, steady),
        "send_wrong_position": difference(
            reference, render(fixture("wrongtap", False), scratch, host_events=True)
        ),
        "echo_replaced": difference(
            reference, render(fixture("reset", False), scratch, host_events=True)
        ),
    }
    print(json.dumps(results, indent=2))
    assert results["frames"] == 3088
    for key in ("original_vs_flat_static", "original_vs_indexed_static", "host_vs_performed_disk"):
        assert results[key] is None, key
    for key in ("edits_omitted", "send_wrong_position", "echo_replaced"):
        mismatch = results[key]
        assert mismatch is not None and mismatch["frame"] == 384, key
