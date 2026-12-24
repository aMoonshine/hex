# Windows x64 portable build

Build Hex with a Windows x64 Rust toolchain, CMake, Ninja, and the Vulkan SDK.
The upstream native Windows configuration uses MSVC. Set `HEX_LOCAL_BUILD=1`
and `HEX_COMMIT` to the source revision, then run `cargo build --release
--locked --bin hex` with the appropriate target. The portable marker also
disables the updater at launch.

For `x86_64-pc-windows-gnu` with LLVM MinGW UCRT, set `CC=clang`,
`CXX=clang++`, `AR=llvm-ar`, `RC=llvm-windres`, and `CXXSTDLIB=c++`.
Use the LLVM MinGW clang linker and Rust's self-contained GNU libraries.
If the native `transcribe-cpp-sys` build produces `ggml*.a` without a `lib`
prefix, copy those archives to the `libggml*.a` names in that build's
`out/lib` directory and rerun Cargo.

Build the companion DLL from [audio.cpp revision 5b95e17](https://github.com/0xShug0/audio.cpp/commit/5b95e17e9ac59fb14d843c16ef0a8e1ca4ca8a67)
using x64 MinGW GCC. Use these CMake options to include just the GigaAM model
family and build for a portable CPU baseline:

```text
-DCMAKE_BUILD_TYPE=Release
-DAUDIOCPP_BUILD_C_API=ON
-DAUDIOCPP_MODEL_SET=custom
-DAUDIOCPP_MODELS=gigaam_asr
-DAUDIOCPP_BUILD_NATIVE_MODEL_MANAGER=OFF
-DENGINE_ENABLE_NATIVE_CPU=OFF
-DENGINE_ENABLE_OPENMP=OFF
-DGGML_OPENMP=OFF
-DENGINE_ENABLE_CUDA=OFF
-DENGINE_ENABLE_VULKAN=OFF
-DENGINE_ENABLE_LLAMAFILE=OFF
-DCMAKE_SHARED_LINKER_FLAGS="-static-libstdc++ -static-libgcc"
```

Build the `audiocpp` target. Pass the resulting DLL to `package.py` as
`--audio-dll`. The script names it `audiocpp.dll` in the archive. Add the
DLLs required by the two binaries using `--dll`, and include the audio.cpp
and runtime license notices using `--license NAME.txt=PATH`. Run the script
with `--help` for the full options. It takes an explicit set of files and
emits the verified ZIP and its SHA-256 file.

### Optional GigaAM v4 Vulkan runtime

Keep the CPU DLL above. Build a second `audiocpp` target from the same
revision in a separate build directory with `-DENGINE_ENABLE_VULKAN=ON`
and the other options unchanged. Put the Vulkan SDK on `CMAKE_PREFIX_PATH`
and its `Bin` on PATH. With MinGW, set `-ffile-prefix-map=<source-root>=hex-source`
in both C and C++ flags to keep local build paths out of the DLL.
Copy the resulting `libaudiocpp.dll` as `audiocpp-vulkan.dll` and pass
that copy to `package.py` via `--dll`. The loader is provided by the GPU driver.

On a Windows x64 host with a working Vulkan GPU, pass `--require-vulkan`
to `smoke_gigaam.py` to check CPU, missing GPU runtime fallback, Auto, GPU
and streaming. Check the active device with `hex status --json` under
`model.backend`, or run `hex model check gigaam_v4 --language ru` for a fresh load.
