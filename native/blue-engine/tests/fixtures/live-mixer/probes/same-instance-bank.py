"""Measure a private same-instance UDO bank on stock Csound 7."""

from ctypes import CDLL, POINTER, c_char_p, c_double, c_int, c_int64, c_void_p, byref
from sys import argv
from threading import Thread
from time import sleep


def run(library_path, use_realtime, use_array):
    library = CDLL(library_path)

    def api(name, result, *arguments):
        fn = getattr(library, "csound" + name)
        fn.restype = result
        fn.argtypes = arguments
        return fn

    pointer = c_void_p
    api("Initialize", c_int, c_int)(3)
    create = api("Create", pointer, pointer, c_char_p)
    destroy = api("Destroy", None, pointer)
    option = api("SetOption", c_int, pointer, c_char_p)
    compile_orc = api("CompileOrc", c_int, pointer, c_char_p, c_int)
    event = api("EventString", None, pointer, c_char_p, c_int)
    start = api("Start", c_int, pointer)
    perform = api("PerformKsmps", c_int, pointer)
    get_samples = api("GetCurrentTimeSamples", c_int64, pointer)
    get_output = api("GetSpout", POINTER(c_double), pointer)
    get_control = api("GetControlChannel", c_double, pointer, c_char_p, POINTER(c_int))
    set_control = api("SetControlChannel", None, pointer, c_char_p, c_double)
    create_messages = api("CreateMessageBuffer", None, pointer, c_int)
    get_message_count = api("GetMessageCnt", c_int, pointer)
    get_message = api("GetFirstMessage", c_char_p, pointer)
    pop_message = api("PopFirstMessage", None, pointer)
    destroy_messages = api("DestroyMessageBuffer", None, pointer)

    declaration = (
        "coldObjects@global:Opcode[] init 16"
        if use_array
        else 'coldScalar@global:Opcode = create(opcoderef("abs"))'
    )
    slot = "coldObjects[0]" if use_array else "coldScalar"
    target = "coldObjects[iSlot]" if use_array else "coldScalar"
    orchestra = f"""
sr=48000
ksmps=64
nchnls=2
0dbfs=1
{declaration}
gkReady chnexport "ready",3
gkReady init 0
gkActive chnexport "live",3
gkActive init 0
instr 1
 aL init 0.125
 aR init -0.25
 if gkActive == 1 then
   aLeft,aRight perf {slot}, aL, aR
   outc aLeft,aRight
 else
   outc aL,aR
 endif
endin
"""
    cold_definition = f"""
opcode BlueColdSlot0, aa, aa
 aL, aR xin
 aDelay delay aL, 0.004
 xout aL + aDelay * 0.5, aR * -2
endop
instr Load
 igoto Prepare
 kgoto Done
Prepare:
 iSlot = p4
 aZero init 0
 {target} create opcoderef("BlueColdSlot0")
 aUnused1,aUnused2 init {target}, aZero, aZero
 chnset 1, "ready"
Done:
endin
"""

    csound = create(None, None)
    create_messages(csound, 0)
    assert option(csound, b"-+rtaudio=null -odac -b128 -B256 -d -m7") == 0
    if use_realtime:
        assert option(csound, b"--realtime") == 0
    assert compile_orc(csound, orchestra.encode(), 0) == 0
    event(csound, b"i1 0 -1\nf0 z", 0)
    assert start(csound) == 0

    def prepare():
        error = c_int()
        while get_samples(csound) < 256:
            sleep(0.0005)
        print("compile starts at", get_samples(csound))
        assert compile_orc(csound, cold_definition.encode(), 0) == 0
        event(csound, b'i "Load" 0 -1 0', 1)
        for _ in range(300):
            if get_control(csound, b"ready", byref(error)) == 1:
                print("initialization receipt at", get_samples(csound))
                # Rule out a too-early use of the stage from the control thread.
                sleep(0.02)
                set_control(csound, b"live", 1)
                return
            sleep(0.001)
        print("private stage never emitted its initialization receipt")

    worker = Thread(target=prepare)
    worker.start()
    trace = []
    while get_samples(csound) < 24000:
        frame = get_samples(csound)
        assert perform(csound) == 0
        pcm = get_output(csound)
        trace.append((frame, get_samples(csound), pcm[0], pcm[1]))
    worker.join()

    print("first four blocks", trace[:4])
    print("first cold output", next((row for row in trace if row[3] == 0.5), None))
    print("zero or skipped blocks", [row for row in trace if row[0] + 64 != row[1] or row[2] == 0][:10])
    print("last block", trace[-1])
    while get_message_count(csound):
        message = get_message(csound)
        if b"ERROR" in message:
            print(message.decode().rstrip())
        pop_message(csound)
    destroy_messages(csound)
    destroy(csound)


if __name__ == "__main__":
    if len(argv) != 4 or argv[2] not in ("ordinary", "realtime") or argv[3] not in ("scalar", "array"):
        raise SystemExit("Usage: same-instance-bank.py <Csound library> <ordinary|realtime> <scalar|array>")
    run(argv[1], argv[2] == "realtime", argv[3] == "array")
