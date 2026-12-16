#pragma once

#include <string_view>

namespace blue::liveOrchestraScope {

// Allow these stock statements only when a voice writes straight to the device.
inline constexpr std::string_view directOutputs[]{
    "out", "out32", "outall", "outc", "outch", "outh", "outo", "outq", "outq1", "outq2",
    "outq3", "outq4", "outs", "outs1", "outs2", "outx"};

// Csound's reserved header variables are readable in a private voice. They
// cannot be assignment targets, opcode outputs or loop counters.
inline constexpr std::string_view readOnlyGlobals[]{
    "sr", "kr", "ksmps", "nchnls", "nchnls_i", "0dbfs", "A4"};

inline constexpr std::string_view counterOperations[]{
    "looplt", "loople", "loopgt", "loopge", "loop_lt", "loop_le", "loop_gt", "loop_ge"};

// Operations that leave the voice, observe the device clock or alter values
// the private address wrapper owns. Keep DSP argument grammar in Csound.
inline constexpr std::string_view externalOperations[]{
    "_in", "active", "alwayson", "assert", "assert_false", "assert_true", "assertfalse",
    "asserttrue", "compileorc", "compilestr", "connect", "copy2ftab", "copya2ftab", "create",
    "date", "date_i", "dbfs", "declare", "delete", "endin", "endop", "ends", "evalstr",
    "exitnow", "ftfree", "ftgen", "ftgenonce", "ftgentmp", "ftload", "ftloadk", "ftresize",
    "ftresizei", "ftsave", "ftsavek", "ftset", "ftslice", "ftslicei", "getinstance", "hvs1",
    "hvs2", "hvs3", "in32", "inch", "inh", "ino", "inq", "ins", "insglobal", "insremot", "instr",
    "inx", "iobuf", "isactive", "killinstance", "loadlib", "maxalloc", "mute",
    "nstance", "nstrnum", "nstrstr", "opcode", "oscinit", "oscinitm",
    "osclisten", "oscraw", "oscsend", "out", "out32", "outall", "outc", "outch", "outh", "outo",
    "outq", "outq1", "outq2", "outq3", "outq4", "outrg", "outs", "outs1", "outs2", "outvalue",
    "outx", "outz", "pause", "perf", "pfield", "play", "prealloc", "ptableiw", "ptablew",
    "pvsftw", "pwrite", "readclock", "readscore", "reinit", "remove", "return", "returnset",
    "rireturn", "scanhammer", "seed", "sensekey", "setksmps", "setoption", "setp", "setscorepos",
    "settempo", "splice", "strecv", "strset", "struct", "stsend", "tablecopy",
    "tablefilter", "tablefilteri", "tablegpw", "tableicopy", "tableigpw", "tableimix", "tableiw",
    "tablemix", "tableshuffle", "tableshufflei", "tablew", "tablewa", "tablewkt", "tablexseg",
    "tabrec", "tabw", "tabw_i", "tabwi", "tempo", "timek", "times", "turnon", "vadd", "vadd_i",
    "vaddi", "vaddv", "vaddv_i", "vaddvi", "vcella", "vco2ft", "vco2ift", "vco2init", "vcopy",
    "vcopy_i", "vcopyi", "vdivv", "vdivv_i", "vdivvi", "vecdelay", "vexp", "vexp_i", "vexpi",
    "vexpseg", "vexpv", "vexpv_i", "vexpvi", "vlinseg", "vmap", "vmirror", "vmult", "vmult_i",
    "vmulti", "vmultv", "vmultv_i", "vmultvi", "vphaseseg", "vport", "vpow", "vpow_i", "vpowi",
    "vpowv", "vpowv_i", "vpowvi", "vrandh", "vrandi", "vsubv", "vsubv_i", "vsubvi", "vtablewa",
    "vtablewi", "vtablewk", "vtabwa", "vtabwi", "vtabwk", "vwrap", "xout", "zacl", "zakinit",
    "zar", "zarg", "zaw", "zawm", "zir", "ziw", "ziwm", "zkcl", "zkr", "zkw", "zkwm"};

inline constexpr std::string_view externalPrefixes[]{
    "arduino", "ats", "chn", "clock", "diskin", "event", "file", "fin", "fout", "fprint",
    "fluid", "hdf5", "inlet", "jack", "lua", "midi", "mclock", "mp3", "noteoff", "noteon",
    "opentext", "outi", "outk", "outlet", "print", "py", "readf", "remote", "rtclock", "sched",
    "scoreline", "serial", "sfload", "sndload", "sockrecv", "socksend", "soundin", "subinstr",
    "system", "turnoff", "unschedule", "wiiconnect", "writesf"};

} // namespace blue::liveOrchestraScope
