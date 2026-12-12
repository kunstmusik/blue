#pragma once

#include <string_view>

namespace blue::liveOrchestraScope {

// Operations that leave the voice, observe the device clock or alter values
// the private address wrapper owns. Keep DSP argument grammar in Csound.
inline constexpr std::string_view externalOperations[]{
    "0dbfs", "active", "alwayson", "assert", "assert_false", "assert_true", "assertfalse",
    "asserttrue", "compileorc", "compilestr", "connect", "create", "date", "date_i",
    "dbfs", "declare", "delete", "endin", "endop", "ends", "evalstr", "exitnow",
    "ftfree", "ftgen", "ftgenonce", "ftgentmp", "ftload", "ftloadk", "ftsave", "ftsavek",
    "getinstance", "_in", "in32", "inch", "inh", "ino", "inq", "ins", "insglobal", "insremot",
    "instr", "inx", "iobuf", "isactive",
    "killinstance", "kr", "ksmps", "loadlib", "maxalloc", "mute", "nchnls", "nchnls_i", "nstrnum",
    "nstrstr", "nstance", "opcode", "oscinit", "oscinitm", "osclisten", "oscraw", "oscsend",
    "out", "out32", "outall", "outc", "outch", "outh", "outo", "outq", "outq1", "outq2",
    "outq3", "outq4", "outrg", "outs", "outs1", "outs2", "outvalue", "outx", "outz",
    "pause", "perf", "pfield", "play", "pwrite", "prealloc", "readclock", "readscore",
    "reinit", "remove", "return", "returnset", "rireturn", "seed", "sensekey", "setksmps",
    "setoption", "setp", "setscorepos", "settempo", "splice", "sr", "strecv", "stsend",
    "strset", "struct", "tabw", "tabw_i", "tablecopy", "tablefilter", "tablegpw",
    "tableicopy", "tableigpw", "tableimix", "tableiw", "tablemix", "tablew", "tablewa",
    "tablewkt", "tempo", "timek", "times", "turnon", "vco2init", "xout",
    "zakinit", "zacl", "zar", "zarg", "zaw", "zawm", "zir", "ziw", "ziwm", "zkcl", "zkr",
    "zkw", "zkwm"};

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
