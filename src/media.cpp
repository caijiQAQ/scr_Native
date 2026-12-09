#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <d2d1.h>
#include <dwrite_3.h>
#include <wincodec.h>
#include <d3d11.h>
#include <d3d10.h>
#include <mfapi.h>
#include <mfmediaengine.h>
#include <shlwapi.h>
#include <wrl/client.h>
#include <wrl/implements.h>
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Make;
using Microsoft::WRL::RuntimeClass;
using Microsoft::WRL::RuntimeClassFlags;
using Microsoft::WRL::ClassicCom;

namespace {
struct Apartment {
    HRESULT result = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    ~Apartment() { if (SUCCEEDED(result)) CoUninitialize(); }
    bool usable() const { return SUCCEEDED(result) || result == RPC_E_CHANGED_MODE; }
};

struct TextServices {
    Apartment com;
    ComPtr<IDWriteFactory> write;
    ComPtr<ID2D1Factory> draw;
    ComPtr<IWICImagingFactory> imaging;
    std::vector<uint8_t> coverage;
    ComPtr<IDWriteFactory5> modern;
    ComPtr<IDWriteInMemoryFontFileLoader> loader;

    TextServices() {
        if (!com.usable()) return;
        DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory),
            reinterpret_cast<IUnknown **>(write.GetAddressOf()));
        D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, draw.GetAddressOf());
        CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER,
            IID_PPV_ARGS(imaging.GetAddressOf()));
    }

    ~TextServices() { if (loader) modern->UnregisterFontFileLoader(loader.Get()); }

    bool memory_fonts() {
        if (loader) return true;
        if (!write || FAILED(write.As(&modern)) || FAILED(modern->CreateInMemoryFontFileLoader(loader.GetAddressOf()))) return false;
        if (SUCCEEDED(modern->RegisterFontFileLoader(loader.Get()))) return true;
        loader.Reset();
        return false;
    }
};

TextServices &text_services() {
    thread_local TextServices services;
    return services;
}

struct MemoryFont {
    ComPtr<IDWriteFontCollection1> collection;
    std::wstring family;
};

struct StrokeRenderer : RuntimeClass<RuntimeClassFlags<ClassicCom>, IDWriteTextRenderer> {
    ID2D1Factory *factory;
    ID2D1RenderTarget *target;
    ID2D1Brush *brush;
    ID2D1StrokeStyle *style;
    float width;

    StrokeRenderer(ID2D1Factory *factory, ID2D1RenderTarget *target, ID2D1Brush *brush,
        ID2D1StrokeStyle *style, float width) : factory(factory), target(target), brush(brush), style(style), width(width) {}

    STDMETHODIMP IsPixelSnappingDisabled(void *, BOOL *disabled) override { *disabled = TRUE; return S_OK; }
    STDMETHODIMP GetCurrentTransform(void *, DWRITE_MATRIX *matrix) override { *matrix = {1, 0, 0, 1, 0, 0}; return S_OK; }
    STDMETHODIMP GetPixelsPerDip(void *, FLOAT *scale) override { *scale = 1; return S_OK; }
    STDMETHODIMP DrawGlyphRun(void *, FLOAT left, FLOAT top, DWRITE_MEASURING_MODE,
        const DWRITE_GLYPH_RUN *run, const DWRITE_GLYPH_RUN_DESCRIPTION *, IUnknown *) override {
        ComPtr<ID2D1PathGeometry> path;
        ComPtr<ID2D1GeometrySink> sink;
        ComPtr<ID2D1TransformedGeometry> positioned;
        HRESULT result = factory->CreatePathGeometry(path.GetAddressOf());
        if (SUCCEEDED(result)) result = path->Open(sink.GetAddressOf());
        if (SUCCEEDED(result)) result = run->fontFace->GetGlyphRunOutline(run->fontEmSize, run->glyphIndices,
            run->glyphAdvances, run->glyphOffsets, run->glyphCount, run->isSideways, run->bidiLevel & 1, sink.Get());
        if (SUCCEEDED(result)) result = sink->Close();
        if (SUCCEEDED(result)) result = factory->CreateTransformedGeometry(path.Get(),
            D2D1::Matrix3x2F::Translation(left, top), positioned.GetAddressOf());
        if (SUCCEEDED(result)) target->DrawGeometry(positioned.Get(), brush, width, style);
        return result;
    }
    STDMETHODIMP DrawUnderline(void *, FLOAT, FLOAT, const DWRITE_UNDERLINE *, IUnknown *) override { return S_OK; }
    STDMETHODIMP DrawStrikethrough(void *, FLOAT, FLOAT, const DWRITE_STRIKETHROUGH *, IUnknown *) override { return S_OK; }
    STDMETHODIMP DrawInlineObject(void *, FLOAT, FLOAT, IDWriteInlineObject *, BOOL, BOOL, IUnknown *) override { return S_OK; }
};

struct EngineNotify : RuntimeClass<RuntimeClassFlags<ClassicCom>, IMFMediaEngineNotify> {
    STDMETHODIMP EventNotify(DWORD event, DWORD_PTR param1, DWORD) override {
        if (event == MF_MEDIA_ENGINE_EVENT_NOTIFYSTABLESTATE && param1)
            SetEvent(reinterpret_cast<HANDLE>(param1));
        return S_OK;
    }
};

struct VideoServices {
    Apartment com;
    bool started = false;
    ComPtr<IMFMediaEngineClassFactory> factory;
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<IMFDXGIDeviceManager> manager;

    HRESULT init_device(D3D_DRIVER_TYPE driver) {
        return D3D11CreateDevice(nullptr, driver, nullptr,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, nullptr, 0,
            D3D11_SDK_VERSION, device.ReleaseAndGetAddressOf(), nullptr, context.ReleaseAndGetAddressOf());
    }

    VideoServices() {
        auto startup = MFStartup(MF_VERSION, MFSTARTUP_FULL);
        if (!com.usable() || FAILED(startup)) {
            std::fprintf(stderr, "[video] initialization: COM 0x%08lx, MF 0x%08lx\n", com.result, startup);
            return;
        }
        started = true;
        auto result = init_device(D3D_DRIVER_TYPE_HARDWARE);
        if (FAILED(result)) result = init_device(D3D_DRIVER_TYPE_WARP);
        if (FAILED(result)) { std::fprintf(stderr, "[video] D3D device: 0x%08lx\n", result); return; }
        ComPtr<ID3D10Multithread> multithread;
        if (SUCCEEDED(device.As(&multithread))) multithread->SetMultithreadProtected(TRUE);
        UINT token = 0;
        if (FAILED(MFCreateDXGIDeviceManager(&token, manager.GetAddressOf())) ||
            FAILED(manager->ResetDevice(device.Get(), token))) return;
        result = CoCreateInstance(CLSID_MFMediaEngineClassFactory, nullptr, CLSCTX_INPROC_SERVER,
            IID_PPV_ARGS(factory.GetAddressOf()));
        if (FAILED(result)) std::fprintf(stderr, "[video] media engine factory: 0x%08lx\n", result);
    }

    ~VideoServices() {
        factory.Reset(); manager.Reset(); context.Reset(); device.Reset();
        if (started) MFShutdown();
    }
};

VideoServices &video_services() {
    thread_local VideoServices services;
    return services;
}

struct Player {
    ComPtr<IMFMediaEngine> engine;
    ComPtr<IMFByteStream> stream;
    ComPtr<ID3D11Texture2D> target, staging;
    DWORD width = 0, height = 0;
    std::vector<uint8_t> pixels;

    ~Player() { if (engine) engine->Shutdown(); }

    bool resize(ID3D11Device *device, DWORD new_width, DWORD new_height) {
        if (new_width == width && new_height == height && target && staging) return true;
        if (!new_width || !new_height || new_width > 8192 || new_height > 8192 ||
            uint64_t(new_width) * new_height > 16777216) return false;
        D3D11_TEXTURE2D_DESC desc{};
        desc.Width = new_width;
        desc.Height = new_height;
        desc.MipLevels = desc.ArraySize = desc.SampleDesc.Count = 1;
        desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
        desc.BindFlags = D3D11_BIND_RENDER_TARGET;
        if (FAILED(device->CreateTexture2D(&desc, nullptr, target.ReleaseAndGetAddressOf()))) return false;
        desc.BindFlags = 0;
        desc.Usage = D3D11_USAGE_STAGING;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
        if (FAILED(device->CreateTexture2D(&desc, nullptr, staging.ReleaseAndGetAddressOf()))) return false;
        pixels.resize(size_t(new_width) * new_height * 4);
        width = new_width;
        height = new_height;
        return true;
    }
};
}

extern "C" {
struct C2Text {
    float advance;
    int32_t x, y, width, height;
    const uint8_t *mask;
    float left, right, ascent, descent, font_ascent, font_descent;
};

void *tw_font_open(IDWriteInMemoryFontFileLoader *loader, const uint8_t *bytes, uint32_t length) {
    auto &services = text_services();
    ComPtr<IDWriteFontFile> file;
    ComPtr<IDWriteFontSetBuilder1> builder;
    ComPtr<IDWriteFontSet> set;
    auto result = std::make_unique<MemoryFont>();
    if (FAILED(loader->CreateInMemoryFontFileReference(services.modern.Get(), bytes, length, nullptr, file.GetAddressOf())) ||
        FAILED(services.modern->CreateFontSetBuilder(builder.GetAddressOf())) || FAILED(builder->AddFontFile(file.Get())) ||
        FAILED(builder->CreateFontSet(set.GetAddressOf())) ||
        FAILED(services.modern->CreateFontCollectionFromFontSet(set.Get(), result->collection.GetAddressOf()))) return nullptr;
    ComPtr<IDWriteFontFamily> family;
    ComPtr<IDWriteLocalizedStrings> names;
    UINT32 count = 0;
    IDWriteFontCollection *collection = result->collection.Get();
    if (FAILED(collection->GetFontFamily(0, family.GetAddressOf())) || FAILED(family->GetFamilyNames(names.GetAddressOf())) ||
        FAILED(names->GetStringLength(0, &count))) return nullptr;
    result->family.resize(size_t(count) + 1);
    if (FAILED(names->GetString(0, result->family.data(), count + 1))) return nullptr;
    return result.release();
}

void *tw_font_create(const uint8_t *bytes, uint32_t length) {
    auto &services = text_services();
    return services.memory_fonts() ? tw_font_open(services.loader.Get(), bytes, length) : nullptr;
}

void tw_font_close(void *font) { delete static_cast<MemoryFont *>(font); }

void c2_text(const wchar_t *family, const wchar_t *text, uint32_t length, float size, uint32_t weight,
    uint32_t italic, float x, float y, uint32_t align, uint32_t baseline, float max_width,
    int32_t width, int32_t height, const void *custom, float stroke, uint32_t join, float miter,
    float scale_x, float scale_y, uint32_t tw, C2Text *output) {
    *output = {};
    if (!length || length > 65536 || !std::isfinite(size) || size <= 0 || size > 4096) return;
    auto &services = text_services();
    if (!services.write) return;
    ComPtr<IDWriteTextFormat> format;
    ComPtr<IDWriteTextLayout> layout;
    const auto style = italic ? DWRITE_FONT_STYLE_ITALIC : DWRITE_FONT_STYLE_NORMAL;
    const auto *font = static_cast<const MemoryFont *>(custom);
    if (FAILED(services.write->CreateTextFormat(font ? font->family.c_str() : family, font ? font->collection.Get() : nullptr,
        static_cast<DWRITE_FONT_WEIGHT>(weight),
        style, DWRITE_FONT_STRETCH_NORMAL, size, L"", format.GetAddressOf()))) return;
    format->SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
    if (FAILED(services.write->CreateTextLayout(text, length, format.Get(), 0, 0, layout.GetAddressOf()))) return;
    DWRITE_TEXT_METRICS metrics{};
    DWRITE_LINE_METRICS line{};
    DWRITE_OVERHANG_METRICS overhang{};
    UINT lines = 0;
    if (FAILED(layout->GetMetrics(&metrics))) return;
    output->advance = metrics.widthIncludingTrailingWhitespace;
    if (tw) {
        if (FAILED(layout->GetLineMetrics(&line, 1, &lines)) || FAILED(layout->GetOverhangMetrics(&overhang))) return;
        const float anchor = align == 1 ? output->advance / 2 : align == 2 ? output->advance : 0;
        const float base = baseline == 1 ? 0 : baseline == 2 ? line.height / 2 : baseline == 3 ? line.height :
            baseline == 4 ? line.baseline * 0.2f : line.baseline;
        output->left = overhang.left + anchor;
        output->right = overhang.right - anchor;
        output->ascent = overhang.top + base;
        output->descent = overhang.bottom - base;
        output->font_ascent = base;
        output->font_descent = line.height - base;
    }
    if (width <= 0 || height <= 0 || width > 16384 || height > 16384 || !services.draw || !services.imaging ||
        !std::isfinite(x) || !std::isfinite(y) || FAILED(layout->GetLineMetrics(&line, 1, &lines)) ||
        FAILED(layout->GetOverhangMetrics(&overhang))) return;
    const float ratio = max_width > 0 && max_width < output->advance ? max_width / output->advance : 1.0f;
    if (align == 1) x -= output->advance * ratio / 2;
    if (align == 2) x -= output->advance * ratio;
    if (baseline == 0) y -= line.baseline;
    if (baseline == 2) y -= line.height / 2;
    if (baseline == 3) y -= line.height;
    if (baseline == 4) y -= line.baseline * 0.2f;
    const float pad = 2 + stroke * std::max({1.0f, scale_x, scale_y}) * std::max(1.0f, miter) / 2;
    x *= scale_x;
    y *= scale_y;
    const auto x0 = static_cast<int32_t>(std::clamp(std::floor(x - std::max(0.0f, overhang.left) * ratio * scale_x - pad), 0.0f, float(width)));
    const auto y0 = static_cast<int32_t>(std::clamp(std::floor(y - std::max(0.0f, overhang.top) * scale_y - pad), 0.0f, float(height)));
    const auto x1 = static_cast<int32_t>(std::clamp(std::ceil(x + std::max(output->advance, overhang.right) * ratio * scale_x + pad), 0.0f, float(width)));
    const auto y1 = static_cast<int32_t>(std::clamp(std::ceil(y + std::max(line.height, overhang.bottom) * scale_y + pad), 0.0f, float(height)));
    const int32_t region_width = x1 - x0, region_height = y1 - y0;
    if (region_width <= 0 || region_height <= 0 || int64_t(region_width) * region_height > 16777216) return;
    ComPtr<IWICBitmap> bitmap;
    ComPtr<ID2D1RenderTarget> target;
    ComPtr<ID2D1SolidColorBrush> brush;
    if (FAILED(services.imaging->CreateBitmap(region_width, region_height, GUID_WICPixelFormat32bppPBGRA,
            WICBitmapCacheOnLoad, bitmap.GetAddressOf())) ||
        FAILED(services.draw->CreateWicBitmapRenderTarget(bitmap.Get(), D2D1::RenderTargetProperties(
            D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM,
                D2D1_ALPHA_MODE_PREMULTIPLIED), 96, 96), target.GetAddressOf())) ||
        FAILED(target->CreateSolidColorBrush(D2D1::ColorF(D2D1::ColorF::White), brush.GetAddressOf()))) return;
    target->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_ALIASED);
    target->SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
    target->BeginDraw();
    target->Clear(D2D1::ColorF(0, 0, 0, 0));
    target->SetTransform(D2D1::Matrix3x2F(ratio * scale_x, 0, 0, scale_y, x - x0, y - y0));
    HRESULT drawn = S_OK;
    if (stroke > 0) {
        ComPtr<ID2D1StrokeStyle> stroke_style;
        const auto properties = D2D1::StrokeStyleProperties(D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
            D2D1_CAP_STYLE_FLAT, static_cast<D2D1_LINE_JOIN>(join), miter);
        drawn = services.draw->CreateStrokeStyle(properties, nullptr, 0, stroke_style.GetAddressOf());
        if (SUCCEEDED(drawn)) {
            auto renderer = Make<StrokeRenderer>(services.draw.Get(), target.Get(), brush.Get(), stroke_style.Get(), stroke);
            drawn = renderer ? layout->Draw(nullptr, renderer.Get(), 0, 0) : E_OUTOFMEMORY;
        }
    } else target->DrawTextLayout(D2D1::Point2F(0, 0), layout.Get(), brush.Get());
    if (FAILED(target->EndDraw()) || FAILED(drawn)) return;
    target.Reset();
    WICRect rect{0, 0, region_width, region_height};
    ComPtr<IWICBitmapLock> lock;
    UINT stride = 0, count = 0;
    BYTE *data = nullptr;
    if (FAILED(bitmap->Lock(&rect, WICBitmapLockRead, lock.GetAddressOf())) ||
        FAILED(lock->GetStride(&stride)) || FAILED(lock->GetDataPointer(&count, &data))) return;
    services.coverage.resize(size_t(region_width) * region_height);
    for (int32_t row = 0; row < region_height; ++row)
        for (int32_t col = 0; col < region_width; ++col)
            services.coverage[size_t(row) * region_width + col] = data[size_t(row) * stride + col * 4 + 3];
    output->x = x0;
    output->y = y0;
    output->width = region_width;
    output->height = region_height;
    output->mask = services.coverage.data();
}

struct C2Video {
    double time, duration;
    uint32_t ready, paused, ended, seeking, error, width, height;
    const uint8_t *pixels;
};

Player *c2_video_open(const wchar_t *name, const wchar_t *path, const uint8_t *data, uint32_t length, uint32_t preload) {
    auto &services = video_services();
    if (!services.factory) return nullptr;
    auto player = std::make_unique<Player>();
    auto notify = Make<EngineNotify>();
    ComPtr<IMFAttributes> attrs;
    HRESULT result = notify ? MFCreateAttributes(attrs.GetAddressOf(), 3) : E_OUTOFMEMORY;
    if (SUCCEEDED(result)) result = attrs->SetUnknown(MF_MEDIA_ENGINE_CALLBACK, notify.Get());
    if (SUCCEEDED(result)) result = attrs->SetUnknown(MF_MEDIA_ENGINE_DXGI_MANAGER, services.manager.Get());
    if (SUCCEEDED(result)) result = attrs->SetUINT32(MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM);
    if (SUCCEEDED(result)) result = services.factory->CreateInstance(0, attrs.Get(), player->engine.GetAddressOf());
    if (SUCCEEDED(result)) result = player->engine->SetPreload(static_cast<MF_MEDIA_ENGINE_PRELOAD>(preload));
    if (SUCCEEDED(result) && path)
        result = MFCreateFile(MF_ACCESSMODE_READ, MF_OPENMODE_FAIL_IF_NOT_EXIST, MF_FILEFLAGS_NONE, path, player->stream.GetAddressOf());
    else if (SUCCEEDED(result)) {
        ComPtr<IStream> stream;
        stream.Attach(SHCreateMemStream(data, length));
        result = stream ? MFCreateMFByteStreamOnStream(stream.Get(), player->stream.GetAddressOf()) : E_OUTOFMEMORY;
    }
    ComPtr<IMFMediaEngineEx> extended;
    if (SUCCEEDED(result)) result = player->engine.As(&extended);
    if (SUCCEEDED(result)) {
        BSTR url = SysAllocString(name);
        result = url ? extended->SetSourceFromByteStream(player->stream.Get(), url) : E_OUTOFMEMORY;
        SysFreeString(url);
    }
    if (FAILED(result)) std::fprintf(stderr, "[video] open: 0x%08lx\n", result);
    return SUCCEEDED(result) ? player.release() : nullptr;
}

void c2_video_close(Player *player) { delete player; }

void c2_video_set(Player *player, uint32_t command, double value) {
    auto engine = player->engine.Get();
    switch (command) {
        case 0: engine->Play(); break;
        case 1: engine->Pause(); break;
        case 2: engine->SetCurrentTime(value); break;
        case 3: engine->SetVolume(value); break;
        case 4: engine->SetMuted(value != 0); break;
        case 5: engine->SetLoop(value != 0); break;
        case 6: engine->SetPlaybackRate(value); break;
    }
}

void c2_video_poll(Player *player, C2Video *output) {
    auto engine = player->engine.Get();
    *output = {};
    output->time = engine->GetCurrentTime();
    output->duration = engine->GetDuration();
    output->ready = engine->GetReadyState();
    output->paused = engine->IsPaused();
    output->ended = engine->IsEnded();
    output->seeking = engine->IsSeeking();
    ComPtr<IMFMediaError> media_error;
    if (SUCCEEDED(engine->GetError(media_error.GetAddressOf())) && media_error) {
        output->error = media_error->GetErrorCode();
        if (output->error) std::fprintf(stderr, "[video] playback: 0x%08lx\n", media_error->GetExtendedErrorCode());
    }
    DWORD width = 0, height = 0;
    if (output->error || FAILED(engine->GetNativeVideoSize(&width, &height))) return;
    output->width = width;
    output->height = height;
    LONGLONG timestamp = 0;
    if (engine->OnVideoStreamTick(&timestamp) != S_OK) return;
    auto &services = video_services();
    if (!player->resize(services.device.Get(), width, height)) { output->error = 3; return; }
    const RECT dest{0, 0, LONG(width), LONG(height)};
    const MFARGB background{0, 0, 0, 255};
    if (FAILED(engine->TransferVideoFrame(player->target.Get(), nullptr, &dest, &background))) {
        output->error = 3;
        return;
    }
    services.context->CopyResource(player->staging.Get(), player->target.Get());
    D3D11_MAPPED_SUBRESOURCE map{};
    if (FAILED(services.context->Map(player->staging.Get(), 0, D3D11_MAP_READ, 0, &map))) { output->error = 3; return; }
    const auto data = static_cast<const uint8_t *>(map.pData);
    for (DWORD row = 0; row < height; ++row) {
        for (DWORD col = 0; col < width; ++col) {
            const auto src = data + size_t(row) * map.RowPitch + size_t(col) * 4;
            const auto dst = player->pixels.data() + (size_t(row) * width + col) * 4;
            dst[0] = src[2]; dst[1] = src[1]; dst[2] = src[0]; dst[3] = 255;
        }
    }
    services.context->Unmap(player->staging.Get(), 0);
    output->pixels = player->pixels.data();
}
}
