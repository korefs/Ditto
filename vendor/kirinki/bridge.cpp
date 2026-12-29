// The Rust recognition worker owns the weights and uses one runner at a time.
#include "global_runner.h"
#include "gpu.h"

struct DittoKirinki {
    kirinki::GlobalRunner runner;
    kirinki::GlobalRunResult result;
    std::unique_ptr<kirinki::Gpu> gpu;
};

extern "C" const char* ditto_gpu_open(DittoKirinki* model) noexcept {
    try {
        model->gpu = kirinki::Gpu::open();
        return model->gpu ? model->gpu->name.c_str() : nullptr;
    } catch (...) { return nullptr; }
}

extern "C" void ditto_gpu_close(DittoKirinki* model) noexcept {
    model->gpu.reset();
}

extern "C" bool ditto_gpu_used(DittoKirinki* model) noexcept {
    return model->gpu && model->gpu->used && !model->gpu->failed;
}

extern "C" DittoKirinki* ditto_kirinki_open(const void* data, size_t bytes, int threads) noexcept {
    try {
        kirinki::KbinFile file;
        if (kirinki::KbinFile::open_memory(data, bytes, false, file) != KIRINKI_OK) return nullptr;
        auto model = std::make_unique<DittoKirinki>();
        auto config = kirinki_config_default();
        config.num_threads = threads;
        if (model->runner.init(std::move(file), config) != KIRINKI_OK) return nullptr;
        return model.release();
    } catch (...) {
        return nullptr;
    }
}

extern "C" const char* ditto_kirinki_hear(DittoKirinki* model, const float* pcm, size_t len, const char* lang, bool gpu) noexcept {
    try {
        auto options = kirinki_global_options_default();
        options.language = kirinki_language_from_code(lang);
        if (options.language == KIRINKI_LANG_INVALID) return nullptr;
        options.mode = KIRINKI_MODE_CLEAN;
        model->result = {};
        kirinki::GpuScope scope(gpu ? model->gpu.get() : nullptr);
        if (model->runner.transcribe(pcm, len, options, model->result) != KIRINKI_OK) return nullptr;
        return model->result.text.c_str();
    } catch (...) {
        return nullptr;
    }
}

extern "C" void ditto_kirinki_close(DittoKirinki* model) noexcept {
    delete model;
}
