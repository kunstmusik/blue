#pragma once

#include <string_view>

namespace blue::liveOrchestraScope {

// Operations that leave the voice, observe the device clock or alter values
// the private address wrapper owns. Keep DSP argument grammar in Csound.
inline constexpr std::string_view externalOperations[]{
    "0dbfs", "_in", "active", "alwayson", "assert", "assert_false", "assert_true", "assertfalse",
    "asserttrue", "compileorc", "compilestr", "connect", "copy2ftab", "copya2ftab", "create",
    "date", "date_i", "dbfs", "declare", "delete", "endin", "endop", "ends", "evalstr",
    "exitnow", "ftfree", "ftgen", "ftgenonce", "ftgentmp", "ftload", "ftloadk", "ftresize",
    "ftresizei", "ftsave", "ftsavek", "ftset", "ftslice", "ftslicei", "getinstance", "hvs1",
    "hvs2", "hvs3", "in32", "inch", "inh", "ino", "inq", "ins", "insglobal", "insremot", "instr",
    "inx", "iobuf", "isactive", "killinstance", "kr", "ksmps", "loadlib", "maxalloc", "mute",
    "nchnls", "nchnls_i", "nstance", "nstrnum", "nstrstr", "opcode", "oscinit", "oscinitm",
    "osclisten", "oscraw", "oscsend", "out", "out32", "outall", "outc", "outch", "outh", "outo",
    "outq", "outq1", "outq2", "outq3", "outq4", "outrg", "outs", "outs1", "outs2", "outvalue",
    "outx", "outz", "pause", "perf", "pfield", "play", "prealloc", "ptableiw", "ptablew",
    "pvsftw", "pwrite", "readclock", "readscore", "reinit", "remove", "return", "returnset",
    "rireturn", "scanhammer", "seed", "sensekey", "setksmps", "setoption", "setp", "setscorepos",
    "settempo", "splice", "sr", "strecv", "strset", "struct", "stsend", "tablecopy",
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

// These stock opcode tokens look like old-style typed global variable names.
inline constexpr std::string_view globalRateOpcodeNames[]{
    "gain", "gammatone", "gauss", "gaussi", "gausstrig", "gbuzz", "gbuzz2"};

} // namespace blue::liveOrchestraScope
