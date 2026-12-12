#include <dlfcn.h>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <iostream>
#include <string>
#include <thread>
#include <vector>
#include <cstdint>
#include <cstdlib>

template <typename P> P sym(void *lib, const char *name) {
  auto pointer = reinterpret_cast<P>(dlsym(lib, name));
  if (!pointer) {
    std::cerr << name << "\n";
    std::exit(2);
  }
  return pointer;
}

int main(int argc, char **argv) {
  if (argc != 3)
    return 2;
  void *library = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
  if (!library)
    return 2;
  auto create = sym<void *(*)(void *, const char *)>(library, "csoundCreate");
  auto destroy = sym<void (*)(void *)>(library, "csoundDestroy");
  auto option = sym<int (*)(void *, const char *)>(library, "csoundSetOption");
  auto compile = sym<int (*)(void *, const char *, int)>(library, "csoundCompileOrc");
  auto score = sym<void (*)(void *, const char *, int)>(library, "csoundEventString");
  auto start = sym<int (*)(void *)>(library, "csoundStart");
  auto perform = sym<int (*)(void *)>(library, "csoundPerformKsmps");
  auto channel = sym<int (*)(void *, void **, const char *, int)>(library, "csoundGetChannelPtr");
  auto spout = sym<const double *(*)(void *)>(library, "csoundGetSpout");
  const auto count = std::stoi(argv[2]);
  std::string orchestra = "sr=48000\nksmps=64\nnchnls=2\n0dbfs=1\n"
      "gkObserved chnexport \"observed\", 3\ngkObserved init 0\n"
      "instr 1\naLeft init 0.25\naRight init -0.25\noutc aLeft,aRight\nendin\n";
  for (int i = 0; i < count; ++i)
    orchestra += "opcode RoomFixture" + std::to_string(i) + ", a, a\naL xin\nxout aL+0.125\nendop\n";
  auto *cs = create(nullptr, nullptr);
  if (option(cs, "-n -d -m0") != 0 || compile(cs, orchestra.c_str(), 0) != 0)
    return 3;
  score(cs, "i1 0 -1\nf0 z", 0);
  if (start(cs) != 0 || perform(cs) != 0)
    return 3;
  void *observed = nullptr;
  if (channel(cs, &observed, "observed", 17) != 0) return 3;
  auto *marker = static_cast<double *>(observed);
  constexpr int iterations = 80;
  std::atomic<int> installed{0};
  std::atomic<bool> failed{false};
  std::vector<int64_t> compileTimes, mergeTimes, ordinaryTimes;
  ordinaryTimes.reserve(500000);
  const auto timed = [](auto call) {
    const auto before = std::chrono::steady_clock::now();
    const auto status = call();
    const auto after = std::chrono::steady_clock::now();
    return std::make_pair(status, std::chrono::duration_cast<std::chrono::nanoseconds>(after-before).count());
  };
  std::thread control([&] {
    for (int index = 1; index <= iterations; ++index) {
      std::string patch = "opcode ColdFixture" + std::to_string(index) +
          ", a, a\naL xin\nxout aL * 0.625\nendop\ngkObserved init " + std::to_string(index) + "\n";
      const auto [result, ns] = timed([&] { return compile(cs, patch.c_str(), 1); });
      compileTimes.push_back(ns);
      if (result != 0) {
        failed.store(true);
        return;
      }
      while (installed.load() < index && !failed.load())
        std::this_thread::yield();
    }
  });
  auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(5);
  while (installed.load() < iterations && !failed.load()) {
    if (std::chrono::steady_clock::now() >= deadline) {
      failed.store(true);
      break;
    }
    const auto [result, ns] = timed([&] { return perform(cs); });
    if (result != 0 || spout(cs)[0] != 0.25 || spout(cs)[127] != -0.25) {
      failed.store(true);
      break;
    }
    const auto applied = static_cast<int>(*marker);
    if (applied > installed.load()) {
      mergeTimes.push_back(ns);
      installed.store(applied);
    } else {
      ordinaryTimes.push_back(ns);
    }
  }
  control.join();
  destroy(cs);
  if (failed.load())
    return 4;
  const auto report = [](const char *name, auto values) {
    std::sort(values.begin(), values.end());
    std::cout << name << " count=" << values.size() << " p50=" << values[values.size()/2]
              << " p99=" << values[values.size()*99/100] << " worst=" << values.back() << " ns\n";
  };
  std::cout << "preexisting_udos=" << count << "\n";
  report("ordinary", ordinaryTimes);
  report("compile", compileTimes);
  report("merge", mergeTimes);
}
