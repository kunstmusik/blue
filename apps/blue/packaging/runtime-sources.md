# Rebuilding the Linux AppImage runtime

The AppImage starts with the [type 2 runtime](https://github.com/AppImage/type2-runtime/tree/fedfad51acc2860b2916a1eef32ba4a500ff31ef) (MIT, see ../AppImage-runtime.txt). This independent executable mounts or extracts the filesystem and launches AppRun. The Debian package also carries these materials for convenience but does not launch the runtime.

The bundled runtime.tar.gz contains the source, Docker build and the upstream patch to libfuse's mount.c. Also included are [libfuse 3.15.0](https://github.com/libfuse/libfuse/releases/tag/fuse-3.15.0) (library under LGPL 2.1, see LGPL2.txt, other source files retain their own terms) and [squashfuse 0.5.2](https://github.com/vasi/squashfuse/tree/0.5.2) (BSD). The [Alpine 3.21 recipes](https://github.com/alpinelinux/aports/tree/8f01bd5af18e4f66b7df105bdd7cab10de2ee1fa) at the upstream runtime build date identify musl 1.2.5 (MIT and accompanying notices), mimalloc 2.1.7 (MIT), zstd 1.5.6 (BSD) and zlib 1.3.2 (zlib). Their notices accompany this file. Blue's apps/blue/packaging/appimage-tools.sh records the downloads and SHA-256 digests.

To modify the runtime or relink with a replacement library on x86-64 Linux, extract runtime.tar.gz, enter the resulting directory and follow BUILD.md. Edit scripts/common/install-dependencies.sh to use your chosen sources and checksums. For offline library inputs, copy the included archives into the Docker build context, add COPY lines to scripts/docker/Dockerfile and replace the two wget calls with local copies named fuse-3.15.0.tar.xz and 0.5.2.tar.gz. The script applies patches/libfuse/mount.c.diff before compiling. The runtime is independent of the Blue executable.

```sh
mkdir output
(cd output && ARCH=x86_64 ../scripts/docker/build-with-docker.sh)
```

To replace the runtime in a local copy, run the original AppImage with --appimage-extract in an empty directory. Run appimagetool with --runtime-file pointing to output/runtime-x86_64, the extracted squashfs-root as input and a new AppImage path as output. The new file will have a different checksum.
