#include "gpu.h"
#include <unordered_map>

#if defined(_WIN64)
#define NOMINMAX
#include <windows.h>
#elif defined(__linux__) && defined(__LP64__)
#include <dlfcn.h>
#endif

namespace kirinki {
#if defined(_WIN64) || (defined(__linux__) && defined(__LP64__))
namespace {
// Driver API only. No CUDA toolkit, redistribution of runtime libraries or
// second model download. Each worker owns a private context on its thread.
struct Cuda final : Gpu {
#ifdef _WIN64
    HMODULE lib = LoadLibraryExW(L"nvcuda.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    auto symbol(const char* name) { return GetProcAddress(lib, name); }
#else
    void* lib = dlopen("libcuda.so.1", RTLD_LOCAL | RTLD_NOW);
    auto symbol(const char* name) { return dlsym(lib, name); }
#endif
    using Ptr = uint64_t;
    void* context = nullptr;
    void* kernel = nullptr;
    struct Buffer { Ptr ptr = 0; size_t bytes = 0; };
    Buffer input, output;
    std::unordered_map<const void*, Ptr> weights;

    int (*destroy)(void*) = nullptr;
    int (*alloc)(Ptr*, size_t) = nullptr;
    int (*release)(Ptr) = nullptr;
    int (*upload)(Ptr, const void*, size_t) = nullptr;
    int (*download)(void*, Ptr, size_t) = nullptr;
    int (*launch)(void*, unsigned, unsigned, unsigned, unsigned, unsigned, unsigned,
                  unsigned, void*, void**, void**) = nullptr;

    ~Cuda() override {
        // Destroying the context also frees all allocations and the module.
        if (context) destroy(context);
#ifdef _WIN64
        if (lib) FreeLibrary(lib);
#else
        if (lib) dlclose(lib);
#endif
    }

    bool init() {
        if (!lib) return false;
        int (*start)(unsigned);
        int (*get)(int*, int);
        int (*describe)(char*, int, int);
        int (*version)(int*);
        int (*create)(void**, unsigned, int);
        int (*load)(void**, const void*);
        int (*find)(void**, void*, const char*);
        int (*memory)(size_t*, size_t*);
#define LOAD(fn, api) if (!(fn = reinterpret_cast<decltype(fn)>(symbol(#api)))) return false
        LOAD(start, cuInit);
        LOAD(get, cuDeviceGet);
        LOAD(describe, cuDeviceGetName);
        LOAD(version, cuDriverGetVersion);
        LOAD(create, cuCtxCreate_v2);
        LOAD(destroy, cuCtxDestroy_v2);
        LOAD(memory, cuMemGetInfo_v2);
        LOAD(load, cuModuleLoadData);
        LOAD(find, cuModuleGetFunction);
        LOAD(alloc, cuMemAlloc_v2);
        LOAD(release, cuMemFree_v2);
        LOAD(upload, cuMemcpyHtoD_v2);
        LOAD(download, cuMemcpyDtoH_v2);
        LOAD(launch, cuLaunchKernel);
#undef LOAD
        static constexpr char source[] =
#include "linear.ptx.inc"
        ;
        int device, driver;
        char label[256] = {};
        size_t free, total;
        void* module;
        if (start(0) || get(&device, 0) || describe(label, sizeof(label), device) || version(&driver)
            || create(&context, 0, device) || memory(&free, &total) || free < 1024ull * 1024 * 1024
            || load(&module, source) || find(&kernel, module, "linear")) return false;
        name = std::string("CUDA ") + label + " " + std::to_string(driver);
        return true;
    }

    bool reserve(Buffer& b, size_t bytes) {
        if (bytes <= b.bytes) return true;
        if (b.ptr && release(b.ptr)) return false;
        if (alloc(&b.ptr, bytes)) return false;
        b.bytes = bytes;
        return true;
    }

    bool multiply(const float* x, const TensorView& w, float* y, unsigned m) override {
        unsigned n = w.rows(), k = w.cols(), groups = (m + 3) / 4;
        auto& matrix = weights[w.data];
        if (!matrix) {
            auto data = unpack(w);
            const size_t bytes = data.size() * sizeof(uint16_t);
            if (alloc(&matrix, bytes) || upload(matrix, data.data(), bytes)) return false;
        }
        if (!reserve(input, size_t(groups) * 4 * k * sizeof(float)) ||
            !reserve(output, size_t(groups) * 4 * n * sizeof(float))) return false;
        void* args[] = { &input.ptr, &matrix, &output.ptr, &n, &k };
        return !upload(input.ptr, x, size_t(m) * k * sizeof(float)) &&
               !launch(kernel, n / 8, groups, 1, 256, 1, 1, 0, nullptr, args, nullptr) &&
               !download(y, output.ptr, size_t(m) * n * sizeof(float));
    }
};
}
#endif

#ifdef _WIN32
std::unique_ptr<Gpu> open_direct_compute();
#endif

std::unique_ptr<Gpu> Gpu::open() {
#if defined(_WIN64) || (defined(__linux__) && defined(__LP64__))
    auto cuda = std::make_unique<Cuda>();
    if (cuda->init()) return cuda;
    cuda.reset();
#endif
#ifdef _WIN32
    return open_direct_compute();
#else
    return nullptr;
#endif
}
}
