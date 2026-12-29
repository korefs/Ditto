// D3D11 hardware fallback for Windows machines without CUDA.
#include "gpu.h"
#include <d3d11.h>
#include <d3dcompiler.h>
#include <wrl/client.h>
#include <unordered_map>

namespace kirinki {
namespace {
using Microsoft::WRL::ComPtr;
using SRV = ComPtr<ID3D11ShaderResourceView>;

// Each group handles eight channels and four frames. The final frame can be
// partial. f16tof32 unpacks pairs of weights, products accumulate in float.
constexpr char shader[] = R"hlsl(
cbuffer Shape : register(b0) { uint n, k, m, pad; };
StructuredBuffer<float> x : register(t0);
StructuredBuffer<uint> weights : register(t1);
RWStructuredBuffer<float> y : register(u0);
groupshared float4 sums[256];
[numthreads(256, 1, 1)]
void main(uint3 group : SV_GroupID, uint id : SV_GroupIndex) {
    uint lane = id % 32, row = group.x * 8 + id / 32, frame = group.y * 4;
    float4 total = 0;
    for (uint j = lane * 2; j < k; j += 64) {
        uint pair = weights[(row * k + j) / 2];
        float2 w = f16tof32(uint2(pair, pair >> 16));
        [unroll] for (uint f = 0; f < 4; ++f) {
            uint pos = (frame + f) * k + j;
            if (frame + f < m) total[f] += dot(w, float2(x[pos], x[pos + 1]));
        }
    }
    sums[id] = total;
    [unroll] for (uint d = 16; d > 0; d >>= 1) {
        GroupMemoryBarrierWithGroupSync();
        if (lane < d) sums[id] += sums[id + d];
    }
    if (lane == 0) {
        [unroll] for (uint f = 0; f < 4; ++f)
            if (frame + f < m) y[(frame + f) * n + row] = sums[id][f];
    }
}
)hlsl";

struct DirectCompute final : Gpu {
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<ID3D11ComputeShader> kernel;
    ComPtr<ID3D11Buffer> shape, input, output, staging;
    ComPtr<ID3D11UnorderedAccessView> target;
    SRV source;
    std::unordered_map<const void*, SRV> weights;
    UINT capacity = 0;

    bool init() {
        D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
        if (FAILED(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr,
            D3D11_CREATE_DEVICE_SINGLETHREADED, &level, 1, D3D11_SDK_VERSION,
            &device, nullptr, &context))) return false;
        ComPtr<IDXGIDevice> dxgi;
        ComPtr<IDXGIAdapter> adapter;
        DXGI_ADAPTER_DESC desc = {};
        if (FAILED(device.As(&dxgi)) || FAILED(dxgi->GetAdapter(&adapter)) ||
            FAILED(adapter->GetDesc(&desc))) return false;
        name = "DirectCompute " + std::to_string(desc.VendorId) + "/" + std::to_string(desc.DeviceId);
        ComPtr<ID3DBlob> code;
        if (FAILED(D3DCompile(shader, sizeof(shader) - 1, nullptr, nullptr, nullptr, "main", "cs_5_0",
            D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, nullptr)) ||
            FAILED(device->CreateComputeShader(code->GetBufferPointer(), code->GetBufferSize(), nullptr, &kernel)))
            return false;
        D3D11_BUFFER_DESC d = {};
        d.ByteWidth = 16;
        d.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
        if (FAILED(device->CreateBuffer(&d, nullptr, &shape))) return false;
        context->CSSetShader(kernel.Get(), nullptr, 0);
        context->CSSetConstantBuffers(0, 1, shape.GetAddressOf());
        return true;
    }

    bool reserve(UINT bytes) {
        if (bytes <= capacity) return true;
        D3D11_BUFFER_DESC d = {};
        d.ByteWidth = bytes;
        d.BindFlags = D3D11_BIND_SHADER_RESOURCE;
        d.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED;
        d.StructureByteStride = 4;
        if (FAILED(device->CreateBuffer(&d, nullptr, &input)) ||
            FAILED(device->CreateShaderResourceView(input.Get(), nullptr, &source))) return false;
        d.BindFlags = D3D11_BIND_UNORDERED_ACCESS;
        if (FAILED(device->CreateBuffer(&d, nullptr, &output)) ||
            FAILED(device->CreateUnorderedAccessView(output.Get(), nullptr, &target))) return false;
        d = {};
        d.ByteWidth = bytes;
        d.Usage = D3D11_USAGE_STAGING;
        d.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
        if (FAILED(device->CreateBuffer(&d, nullptr, &staging))) return false;
        context->CSSetUnorderedAccessViews(0, 1, target.GetAddressOf(), nullptr);
        capacity = bytes;
        return true;
    }

    bool multiply(const float* x, const TensorView& w, float* y, unsigned m) override {
        const UINT n = w.rows(), k = w.cols();
        if (!reserve(m * (n > k ? n : k) * 4)) return false;
        auto& matrix = weights[w.data];
        if (!matrix) {
            auto data = unpack(w);
            D3D11_SUBRESOURCE_DATA init = {data.data()};
            D3D11_BUFFER_DESC d = {};
            d.ByteWidth = n * k * 2;
            d.BindFlags = D3D11_BIND_SHADER_RESOURCE;
            d.Usage = D3D11_USAGE_IMMUTABLE;
            d.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED;
            d.StructureByteStride = 4;
            ComPtr<ID3D11Buffer> b;
            if (FAILED(device->CreateBuffer(&d, &init, &b)) ||
                FAILED(device->CreateShaderResourceView(b.Get(), nullptr, &matrix))) return false;
        }
        UINT sizes[] = {n, k, m, 0};
        context->UpdateSubresource(shape.Get(), 0, nullptr, sizes, 0, 0);
        D3D11_BOX box = {0, 0, 0, m * k * 4, 1, 1};
        context->UpdateSubresource(input.Get(), 0, &box, x, 0, 0);
        ID3D11ShaderResourceView* args[] = {source.Get(), matrix.Get()};
        context->CSSetShaderResources(0, 2, args);
        context->Dispatch(n / 8, (m + 3) / 4, 1);
        box.right = m * n * 4;
        context->CopySubresourceRegion(staging.Get(), 0, 0, 0, 0, output.Get(), 0, &box);
        D3D11_MAPPED_SUBRESOURCE map;
        if (FAILED(context->Map(staging.Get(), 0, D3D11_MAP_READ, 0, &map))) return false;
        memcpy(y, map.pData, box.right);
        context->Unmap(staging.Get(), 0);
        return true;
    }
};
}

std::unique_ptr<Gpu> open_direct_compute() {
    auto gpu = std::make_unique<DirectCompute>();
    if (gpu->init()) return gpu;
    return nullptr;
}
}
