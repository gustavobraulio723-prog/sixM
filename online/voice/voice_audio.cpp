#include "voice_audio.h"

#include "ma_config.h"
#include "miniaudio.h"
#include "voice_settings.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <deque>
#include <mutex>

namespace lvvoice {

struct Audio::Impl {
    Audio* self = nullptr;
    ma_context ctx{};
    bool ctxOk = false;
    ma_device cap{}, play{};
    bool capOk = false, playOk = false;
    std::mutex m;
    std::vector<float> ring; // microfone
    size_t head = 0, count = 0;
    std::vector<float> loopRing; // teste do microfone
    size_t lHead = 0, lCount = 0;
    std::string inName, outName;
    float peak = -100.f;

    void push(std::vector<float>& r, size_t& h, size_t& c, const float* s, size_t n) {
        for (size_t i = 0; i < n; i++) {
            size_t tail = (h + c) % r.size();
            r[tail] = s[i];
            if (c < r.size()) c++;
            else h = (h + 1) % r.size(); // cheio: descarta o mais antigo
        }
    }
    size_t pop(std::vector<float>& r, size_t& h, size_t& c, float* out, size_t n) {
        size_t k = std::min(n, c);
        for (size_t i = 0; i < k; i++) out[i] = r[(h + i) % r.size()];
        h = (h + k) % r.size();
        c -= k;
        return k;
    }

    static void onCapture(ma_device* dev, void*, const void* in, ma_uint32 frames) {
        auto* d = (Impl*)dev->pUserData;
        const float* s = (const float*)in;
        float db = levelDb(s, (int)frames);
        // pico com queda suave (medidor do launcher)
        float cur = d->self->inputDb_.load();
        d->self->inputDb_.store(db > cur ? db : std::max(db, cur - 1.5f));
        std::lock_guard lk(d->m);
        d->push(d->ring, d->head, d->count, s, frames);
        if (d->self->loopback) d->push(d->loopRing, d->lHead, d->lCount, s, frames);
    }
    static void onPlay(ma_device* dev, void* out, const void*, ma_uint32 frames) {
        auto* d = (Impl*)dev->pUserData;
        float* o = (float*)out;
        if (d->self->loopback) {
            thread_local std::vector<float> mono;
            mono.resize(frames);
            size_t got;
            {
                std::lock_guard lk(d->m);
                got = d->pop(d->loopRing, d->lHead, d->lCount, mono.data(), frames);
            }
            float g = d->self->loopbackGain.load();
            for (ma_uint32 i = 0; i < frames; i++) o[i * 2] = o[i * 2 + 1] = i < got ? std::clamp(mono[i] * g, -1.f, 1.f) : 0.f;
            return;
        }
        if (d->self->render) d->self->render(o, (int)frames);
        else memset(o, 0, frames * 2 * sizeof(float));
    }

    bool context(std::string* err) {
        if (ctxOk) return true;
        if (ma_context_init(nullptr, 0, nullptr, &ctx) != MA_SUCCESS) {
            if (err) *err = "não consegui abrir o sistema de áudio";
            return false;
        }
        ctxOk = true;
        return true;
    }
    bool findId(ma_device_type type, const std::string& name, ma_device_id& id, std::string& actual) {
        ma_device_info *pb = nullptr, *cp = nullptr;
        ma_uint32 nb = 0, nc = 0;
        if (ma_context_get_devices(&ctx, &pb, &nb, &cp, &nc) != MA_SUCCESS) return false;
        ma_device_info* list = type == ma_device_type_capture ? cp : pb;
        ma_uint32 n = type == ma_device_type_capture ? nc : nb;
        for (ma_uint32 i = 0; i < n; i++)
            if (name == list[i].name) {
                id = list[i].id;
                actual = list[i].name;
                return true;
            }
        return false;
    }
};

Audio::Audio() : d_(std::make_unique<Impl>()) { d_->self = this; }

Audio::~Audio() {
    stop();
    if (d_->ctxOk) ma_context_uninit(&d_->ctx);
}

bool Audio::listDevices(std::vector<AudioDevice>& inputs, std::vector<AudioDevice>& outputs, std::string* err) {
    inputs.clear();
    outputs.clear();
    ma_context ctx;
    if (ma_context_init(nullptr, 0, nullptr, &ctx) != MA_SUCCESS) {
        if (err) *err = "não consegui abrir o sistema de áudio";
        return false;
    }
    ma_device_info *pb = nullptr, *cp = nullptr;
    ma_uint32 nb = 0, nc = 0;
    bool ok = ma_context_get_devices(&ctx, &pb, &nb, &cp, &nc) == MA_SUCCESS;
    if (ok) {
        for (ma_uint32 i = 0; i < nc; i++) inputs.push_back({cp[i].name, cp[i].isDefault != 0});
        for (ma_uint32 i = 0; i < nb; i++) outputs.push_back({pb[i].name, pb[i].isDefault != 0});
    } else if (err) {
        *err = "não consegui listar os dispositivos de áudio";
    }
    ma_context_uninit(&ctx);
    return ok;
}

bool Audio::start(const std::string& input, const std::string& output, bool capture, bool playback, std::string* err) {
    stop();
    Impl& d = *d_;
    if (!d.context(err)) return false;
    {
        std::lock_guard lk(d.m);
        d.ring.assign(kRate, 0.f); // 1 s
        d.head = d.count = 0;
        d.loopRing.assign(kRate / 2, 0.f);
        d.lHead = d.lCount = 0;
    }
    if (capture) {
        ma_device_config c = ma_device_config_init(ma_device_type_capture);
        c.capture.format = ma_format_f32;
        c.capture.channels = 1;
        c.sampleRate = kRate;
        c.periodSizeInMilliseconds = 10;
        c.dataCallback = Impl::onCapture;
        c.pUserData = &d;
        ma_device_id id;
        d.inName = "padrão do Windows";
        if (!input.empty() && d.findId(ma_device_type_capture, input, id, d.inName)) c.capture.pDeviceID = &id;
        if (ma_device_init(&d.ctx, &c, &d.cap) != MA_SUCCESS || ma_device_start(&d.cap) != MA_SUCCESS) {
            if (err) *err = "não consegui abrir o microfone" + (input.empty() ? std::string() : " \"" + input + "\"");
            ma_device_uninit(&d.cap);
        } else {
            d.capOk = true;
        }
    }
    if (playback) {
        ma_device_config c = ma_device_config_init(ma_device_type_playback);
        c.playback.format = ma_format_f32;
        c.playback.channels = 2;
        c.sampleRate = kRate;
        c.periodSizeInMilliseconds = 10;
        c.dataCallback = Impl::onPlay;
        c.pUserData = &d;
        ma_device_id id;
        d.outName = "padrão do Windows";
        if (!output.empty() && d.findId(ma_device_type_playback, output, id, d.outName)) c.playback.pDeviceID = &id;
        if (ma_device_init(&d.ctx, &c, &d.play) != MA_SUCCESS || ma_device_start(&d.play) != MA_SUCCESS) {
            if (err) *err = "não consegui abrir a saída de som" + (output.empty() ? std::string() : " \"" + output + "\"");
            ma_device_uninit(&d.play);
        } else {
            d.playOk = true;
        }
    }
    return (!capture || d.capOk) && (!playback || d.playOk);
}

void Audio::stop() {
    if (d_->capOk) ma_device_uninit(&d_->cap);
    if (d_->playOk) ma_device_uninit(&d_->play);
    d_->capOk = d_->playOk = false;
    inputDb_ = -100.f;
}

bool Audio::capturing() const { return d_->capOk; }
bool Audio::playing() const { return d_->playOk; }
std::string Audio::inputName() const { return d_->capOk ? d_->inName : ""; }
std::string Audio::outputName() const { return d_->playOk ? d_->outName : ""; }

size_t Audio::available() {
    std::lock_guard lk(d_->m);
    return d_->count;
}

int Audio::read(float* out, int n) {
    std::lock_guard lk(d_->m);
    return (int)d_->pop(d_->ring, d_->head, d_->count, out, (size_t)n);
}

} // namespace lvvoice
