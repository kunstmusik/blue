# Third-party notices

- **libzmq 4.3.5**, acquired through the committed vcpkg baseline and statically linked into release executables. Licensed under MPL-2.0. See `../../LICENSES/MPL-2.0.txt` and the [4.3.5 source](https://github.com/zeromq/libzmq/tree/v4.3.5).
- **[libsodium 1.0.22](https://github.com/jedisct1/libsodium/tree/1.0.22-RELEASE)** provides CURVE support for the static libzmq build. Preserve the [ISC notice](../../LICENSES/libsodium-ISC.txt).
- **Boost.Multiprecision 1.91.0** and its Boost header dependencies, acquired through vcpkg. Licensed under BSL-1.0. See `../../LICENSES/BSL-1.0.txt` and [upstream source](https://www.boost.org/).
- **Csound 7** is dynamically loaded at runtime. The optional Blue Score voice host and live mixer compile against the public LGPL-2.1-or-later plugin SDK declarations for opcode arguments, callbacks, instrument references and string channels. The Windows confined WAV renderer uses the same SDK's soundfile callback declarations. Blue distributes its own implementations. The Csound library and headers are supplied separately. See `../../LICENSES/LGPL-2.1-or-later.txt`. [Csound 7 SDK and license](https://github.com/csound/csound/tree/7.0.0)

Blue Engine source is MIT; the released executable contains these separately licensed components.
