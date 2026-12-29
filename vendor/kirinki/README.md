# Kirinki-Global in Ditto

Ditto builds the portable C++20 runtime and the Apple silicon Swift runtime from [Feanor Labs Kirinki, revision 6a85a4f](https://github.com/Feanor-Labs/kirinki/tree/6a85a4f4f714ee8ef60035964fdc5d72d4138e61). See [LICENSE](LICENSE) and [NOTICE](NOTICE). The optional models are downloaded separately from [Feanor Labs](https://huggingface.co/FeanorLabs/Kirinki-Global).

Only the Global runner, its dependencies and the two language functions from the upstream C API are included. Ditto adds a small C interface in `bridge.cpp`. Rust validates the model, owns its memory until the runner shuts down and submits mono 16 kHz audio on a single worker.

The Windows build uses standard C++ threading primitives in `win_threads.h` and the in-memory loader in place of POSIX file operations. The x86-64 build reuses unpacked rows across frames and uses AVX2 and FMA. Apple silicon uses the upstream NEON path.

Ditto adds an optional dispatch in `src/lut_gemm.cpp` for large linear projections. The CUDA driver loads the embedded PTX kernel on Windows and Linux. Windows also supports DirectCompute through D3D11. Device buffers belong to one worker and use half-precision weights with single-precision accumulation. A failed dispatch returns to the CPU path. Neither build requires the CUDA toolkit.

The `apple` directory contains the Swift SDK files used by Kirinki-Global and Ditto's C bridge. The transcriber uses explicit compute units, checks prediction outputs and gates the optional compiled models on macOS 15. The Swift archive is built with the Xcode toolchain on Apple silicon. The portable and Core ML archives have separate pinned hashes.
