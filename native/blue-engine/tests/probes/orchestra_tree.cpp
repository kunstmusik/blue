// Standalone POSIX research probe. Run in a disposable process with the
// matching Csound 7 SDK and library. No project input or audio device.
#include <csound.h>
#include <csound_compiler.h>
#include <dlfcn.h>

#include <cstdio>
#include <stdexcept>
#include <string_view>

namespace {
using View = std::string_view;

void require(bool condition, const char *reason) {
  if (!condition) throw std::runtime_error(reason);
}

template<class Function>
Function symbol(void *library, const char *name) {
  auto fn = reinterpret_cast<Function>(dlsym(library, name));
  require(fn != nullptr, name);
  return fn;
}

// Bind to the requested library even if another framework version is installed.
struct Api {
  void *library;
#define BIND(name) decltype(&name) name##Fn = symbol<decltype(&name)>(library, #name)
  BIND(csoundCreate);
  BIND(csoundDestroy);
  BIND(csoundSetOption);
  BIND(csoundCompileOrc);
  BIND(csoundParseOrc);
  BIND(csoundDeleteTree);
  BIND(csoundCompileTree);
  BIND(csoundStart);
  BIND(csoundPerformKsmps);
  BIND(csoundEvent);
  BIND(csoundGetSpout);
  BIND(csoundErrCnt);
#undef BIND
};

struct Session {
  const Api &api;
  CSOUND *cs = api.csoundCreateFn(nullptr, nullptr);
  explicit Session(const Api &a) : api(a) {
    require(cs != nullptr, "create");
    if (api.csoundSetOptionFn(cs, "-n -d -m0")) {
      api.csoundDestroyFn(cs);
      throw std::runtime_error("options");
    }
  }
  Session(const Session &) = delete;
  ~Session() { if (cs) api.csoundDestroyFn(cs); }

  int compile(const char *source) { return api.csoundCompileOrcFn(cs, source, 0); }
  void start() {
    require(!compile("sr=48000\nksmps=24\nnchnls=2\n0dbfs=1\ninstr 1\nendin\n"), "startup");
    require(!api.csoundStartFn(cs), "start");
  }
  double play() {
    const cs_float event[] = {98, 0, 1};
    api.csoundEventFn(cs, 0, event, 3, 0);
    require(!api.csoundPerformKsmpsFn(cs), "perform");
    return api.csoundGetSpoutFn(cs)[0];
  }
};

struct Parse {
  Session &s;
  TREE *tree;
  Parse(Session &session, const char *source)
      : s(session), tree(s.api.csoundParseOrcFn(s.cs, source)) {}
  Parse(const Parse &) = delete;
  ~Parse() { if (tree) s.api.csoundDeleteTreeFn(s.cs, tree); }
};

const char *text(const TREE *node) {
  return node && node->value && node->value->lexeme ? node->value->lexeme : "";
}

int operands(const TREE *node) {
  int count = 0;
  for (; node; node = node->next) {
    std::printf(" %s", text(node));
    ++count;
  }
  return count;
}

// The fixture deliberately contains forbidden writes and an incomplete
// outch. Only parse it. Match the two fixture IDs, never private parser enums.
void inspect(Session &s) {
  Parse parsed(s, R"orc(
gaBus init 0
opcode OurFX, a, a
aIn xin
xout aIn
endop
instr 20
eventLevel:i = p5
Smsg = "event p1 = 4"
; event "i", 1, 0, 1
/* schedule 2, 0, 1 */
iA[] fillarray 1, 2
for iValue in iA do
 iValue += 1
od
aSig = OurFX(zdf_ladder(vco2(eventLevel,p4),800,0.5))
aSig *= linen:a(1,0,p3,.02)
gaBus += aSig
outch 1, aSig, nchnls, aSig
endin
instr 21
p1 = 1
nchnls:i init 5
Here:
loop_lt ((nchnls)),1,0,Here
event "i", 1, 0, 2
aSig = gaBus
outch 1, aSig, 2
endin
)orc");
  require(parsed.tree, "fixture did not parse");
  int voices = 0;
  for (auto *top = parsed.tree->next; top; top = top->next) {
    View id = text(top->left);
    if (id != "20" && id != "21") continue;
    ++voices;
    bool event = false, loopWrite = false, header = false, pfield = false, odd = false;
    bool readWidth = false, bus = false, local = false, udo = false, filter = false;
    std::printf("instrument %s\n", text(top->left));
    for (auto *op = top->right; op; op = op->next) {
      const View name = text(op);
      std::printf("  %3d %-18s outputs", op->line, text(op));
      operands(op->left);
      std::printf(" | inputs");
      const int count = operands(op->right);
      std::puts("");
      for (auto *out = op->left; out; out = out->next) {
        const View dest = text(out);
        header |= dest == "nchnls";
        pfield |= dest == "p1";
        bus |= dest == "gaBus";
        local |= dest == "eventLevel";
        if (dest == "iA") std::printf("  observed array tag %d\n", out->type);
      }
      if (name == "outch") {
        odd |= count % 2 != 0;
        for (auto *arg = op->right; arg; arg = arg->next)
          readWidth |= View(text(arg)) == "nchnls";
      }
      // A policy must know which *inputs* an operation mutates.
      loopWrite |= name == "loop_lt" && View(text(op->right)) == "nchnls";
      udo |= name == "OurFX";
      filter |= name == "zdf_ladder";
      event |= name == "event";
    }
    if (id == "20")
      require(local && readWidth && bus && filter && udo && !event && !odd &&
              !loopWrite && !header && !pfield, "voice 20 dependencies");
    else
      require(header && pfield && loopWrite && event && odd, "voice 21 dependencies");
  }
  require(voices == 2, "missing fixture voice");
}

// Print observations rather than requiring an upstream state leak to persist.
void state(Session &s, View mode) {
  s.start();
  if (mode == "compile") {
    {
      Parse parsed(s, "instr 98\naSig = 0.125\nout aSig\nendin\n");
      require(parsed.tree && !s.api.csoundCompileTreeFn(s.cs, parsed.tree, 0), "compile tree");
    }
    require(s.play() == 0.125, "compiled output");
    std::puts("first sample 0.125 after deleting the compiled tree");
    return;
  }
  const bool udo = mode == "udo" || mode == "udo-control";
  if (udo) require(!s.compile("opcode ProbeUDO, i, 0\nxout 77\nendop\n"), "initial UDO");
  if (mode == "udo" || mode == "macro") {
    Parse draft(s, udo ? "opcode ProbeUDO, i, 0\nxout 42\nendop\n"
                       : "#define TREE_PROBE #42#\ninstr 97\niX InvalidProbeOp\nendin\n");
    std::printf("draft parse %s\n", draft.tree ? "returned a tree" : "failed");
  }
  const int result = s.compile(udo
    ? "instr 98\niX ProbeUDO\naSig = iX/128\nout aSig\nendin\n"
    : "instr 98\niX = $TREE_PROBE\naSig = iX/128\nout aSig\nendin\n");
  std::printf("consumer compile %d\n", result);
  if (mode == "macro-control") require(result != 0, "unexpected predefined macro");
  if (mode == "udo-control") require(result == 0, "UDO control compile");
  if (!result) {
    const auto errors = s.api.csoundErrCntFn(s.cs);
    const double sample = s.play();
    if (mode == "udo-control") require(sample * 128 == 77, "UDO control output");
    std::printf("first sample x128 = %g, additional errors %d\n", sample * 128,
                s.api.csoundErrCntFn(s.cs) - errors);
  }
}
} // namespace

int main(int argc, char **argv) try {
  require(argc == 3, "usage: orchestra_tree LIBRARY inspect|compile|macro-control|macro|udo-control|udo");
  auto *lib = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
  if (!lib) throw std::runtime_error(dlerror());
  const Api api{lib};
  Session session(api);
  const View mode = argv[2];
  if (mode == "inspect") inspect(session);
  else if (mode == "compile" || mode == "macro-control" || mode == "macro" ||
           mode == "udo-control" || mode == "udo") state(session, mode);
  else throw std::runtime_error("unknown probe mode");
  return 0;
} catch (const std::exception &ex) {
  std::fprintf(stderr, "%s\n", ex.what());
  return 1;
}
