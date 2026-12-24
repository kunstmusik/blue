// Runs the built engine: `options` needs no Csound; `listing` skips without it.
#include <sys/wait.h>

#include <cassert>
#include <cstdio>
#include <iostream>
#include <string>

namespace {

struct Result {
  int code;
  std::string output;
};

Result run(const std::string &engine, const std::string &arguments) {
  const std::string command = "'" + engine + "' " + arguments + " 2>/dev/null";
  FILE *pipe = popen(command.c_str(), "r");
  assert(pipe);
  Result result;
  char buffer[4096];
  for (size_t count; (count = fread(buffer, 1, sizeof(buffer), pipe)) > 0;) {
    result.output.append(buffer, count);
  }
  const int status = pclose(pipe);
  result.code = WIFEXITED(status) ? WEXITSTATUS(status) : -1;
  return result;
}

} // namespace

int main(int argc, char **argv) {
  assert(argc == 3);
  const std::string engine = argv[1];

  if (std::string(argv[2]) == "options") {
    for (const auto *arguments :
         {"--opcodes", "--opcodes --json", "--list-io --json --opcodes",
          "--run-csound --opcodes -- -n x.csd", "--probe-csound --opcodes",
          "--probe-csound --json --opcodes --csound-library relative",
          "--probe-csound --json --opcodes --audio-module x"}) {
      const auto result = run(engine, arguments);
      assert(result.code == 64 && result.output.empty());
    }
    // A library that cannot load is a reported failure, not an empty list.
    const auto missing = run(
        engine, "--probe-csound --json --opcodes --csound-library /no/such/csound");
    assert(missing.code == 2);
    assert(missing.output.find("\"opcodesError\":\"") != std::string::npos);
    assert(missing.output.find("\"opcodes\":") == std::string::npos);
  } else {
    const auto ordinary = run(engine, "--probe-csound --json");
    if (ordinary.code == 2) return 77;
    assert(ordinary.code == 0);
    assert(ordinary.output.find("\"csound-opcodes-v1\"") != std::string::npos);
    assert(ordinary.output.find("\"opcodes\":") == std::string::npos);

    const auto listing = run(engine, "--probe-csound --json --opcodes");
    assert(listing.code == 0);
    // Exactly the ordinary report plus the list, on one line.
    const auto prefix = ordinary.output.substr(0, ordinary.output.size() - 2);
    assert(listing.output.rfind(prefix + ",\"opcodes\":[{", 0) == 0);
    assert(listing.output.find('\n') == listing.output.size() - 1);
    assert(listing.output.find("{\"name\":\"oscili\",\"outputs\":\"a\",") !=
           std::string::npos);
  }

  std::cout << "Opcode probe process tests passed\n";
  return 0;
}
