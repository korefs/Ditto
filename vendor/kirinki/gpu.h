#pragma once
#include "lut_gemm.h"
#include <memory>
#include <string>
#include <vector>

namespace kirinki {
// Only valid during a call to GlobalRunner::transcribe on its owning thread.
// No model pointers or device allocations are shared between recognizers.
struct Gpu {
    std::string name;
    bool failed = false;
    bool used = false;
    virtual ~Gpu() = default;
    virtual bool multiply(const float* x, const TensorView& w, float* y, unsigned m) = 0;
    static std::unique_ptr<Gpu> open();

    static std::vector<uint16_t> unpack(const TensorView& w) {
        std::vector<uint16_t> data(size_t(w.rows()) * w.cols());
        for (unsigned i = 0; i < w.rows(); ++i)
            embedding_lookup_f16(w, i, data.data() + size_t(i) * w.cols(), KIRINKI_ISA_FORCE_SCALAR);
        return data;
    }
};

inline thread_local Gpu* active_gpu = nullptr;
struct GpuScope {
    explicit GpuScope(Gpu* gpu) { active_gpu = gpu; }
    ~GpuScope() { active_gpu = nullptr; }
};
}
