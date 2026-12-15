#include "voice_codec.h"

#include <opus.h>

#include <algorithm>
#include <chrono>
#include <cmath>

namespace lvvoice {

static int64_t steadyMs() {
    return std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
}

static inline int16_t seqDiff(uint16_t a, uint16_t b) { return (int16_t)(uint16_t)(a - b); } // a - b, com a volta do contador

Gains spatialize(float lx, float ly, float lz, float headingDeg, float sx, float sy, float sz, float range) {
    Gains g;
    float dx = sx - lx, dy = sy - ly, dz = sz - lz;
    float d = std::sqrt(dx * dx + dy * dy + dz * dz);
    if (range <= 0 || d >= range) return g;
    // volume: cheio até 1 m, cai suave até zero no limite do alcance
    float t = std::clamp((d - 1.f) / std::max(range - 1.f, 0.01f), 0.f, 1.f);
    float vol = (1.f - t) * (1.f - t) * (0.35f + 0.65f * (1.f - t));
    vol = std::clamp(vol, 0.f, 1.f);
    // direção relativa: -1 = esquerda, +1 = direita (equal-power pan); atrás fica um pouco mais baixo
    float pan = 0, front = 1;
    if (std::sqrt(dx * dx + dy * dy) > 0.25f) {
        float bearing = std::atan2(dx, dy);                    // 0 = norte, sentido horário
        float rel = bearing - headingDeg * 3.14159265f / 180.f;
        pan = std::sin(rel) * 0.85f;                           // não isola 100% num ouvido
        front = std::cos(rel);
    }
    float behind = front < 0 ? 1.f + 0.2f * front : 1.f;      // até -20% atrás
    float a = (pan + 1.f) * 0.25f * 3.14159265f;               // 0..pi/2
    g.left = vol * behind * std::cos(a) * 1.41421356f; // no centro: 1 em cada ouvido
    g.right = vol * behind * std::sin(a) * 1.41421356f;
    g.left = std::min(g.left, 1.f);
    g.right = std::min(g.right, 1.f);
    return g;
}

// ------------------------------------------------------------------ transmissor

Transmitter::Transmitter() {
    int err = 0;
    enc_ = opus_encoder_create(kRate, 1, OPUS_APPLICATION_VOIP, &err);
    if (enc_) {
        opus_encoder_ctl(enc_, OPUS_SET_BITRATE(24000));
        opus_encoder_ctl(enc_, OPUS_SET_COMPLEXITY(5));
        opus_encoder_ctl(enc_, OPUS_SET_INBAND_FEC(1));         // recupera um pacote perdido a partir do seguinte
        opus_encoder_ctl(enc_, OPUS_SET_PACKET_LOSS_PERC(10));
        opus_encoder_ctl(enc_, OPUS_SET_SIGNAL(OPUS_SIGNAL_VOICE));
    }
}

Transmitter::~Transmitter() {
    if (enc_) opus_encoder_destroy(enc_);
}

int Transmitter::process(const float* frame, bool pushToTalk, bool wantTalk, float vadDb, uint8_t* out, int max) {
    lastDb_ = levelDb(frame, kFrame);
    bool open = pushToTalk ? wantTalk : lastDb_ > vadDb;
    if (open) hangFrames_ = pushToTalk ? 5 : 20; // segura 100 ms (PTT) / 400 ms (automático) depois de parar
    else if (hangFrames_ > 0) hangFrames_--;
    talking_ = open || hangFrames_ > 0;
    if (!talking_ || !enc_) return 0;
    int n = opus_encode_float(enc_, frame, kFrame, out, max);
    if (n <= 0) return 0;
    seq_++;
    return n;
}

// ------------------------------------------------------------------ mixer

Mixer::Speaker::~Speaker() {
    if (dec) opus_decoder_destroy(dec);
}

Mixer::Mixer() = default;
Mixer::~Mixer() = default;

void Mixer::push(uint16_t speaker, uint16_t seq, uint8_t range, const uint8_t* data, int n, int64_t nowMs) {
    if (n <= 0 || n > 1000) return;
    std::lock_guard lk(m_);
    auto& sp = sp_[speaker];
    if (!sp) {
        sp = std::make_unique<Speaker>();
        int err = 0;
        sp->dec = opus_decoder_create(kRate, 1, &err);
    }
    Speaker& s = *sp;
    if (s.playing && seqDiff(seq, s.expected) < 0) return; // chegou atrasado demais
    if (s.packets.size() >= 50) s.packets.erase(s.packets.begin());
    s.packets[seq].assign(data, data + n);
    s.range = range;
    s.lastPacket = nowMs;
    s.arrived = steadyMs();
}

void Mixer::setListener(float x, float y, float z, float h) {
    std::lock_guard lk(m_);
    lx_ = x, ly_ = y, lz_ = z, lh_ = h;
}

void Mixer::setSpeakerPos(uint16_t speaker, float x, float y, float z) {
    std::lock_guard lk(m_);
    auto it = sp_.find(speaker);
    if (it == sp_.end()) return;
    it->second->x = x, it->second->y = y, it->second->z = z;
    it->second->hasPos = true;
}

bool Mixer::nextFrame(Speaker& s) {
    if (s.packets.empty() && !s.playing) return false;
    auto earliest = [&]() {
        uint16_t ref = s.playing ? s.expected : s.packets.begin()->first;
        uint16_t best = s.packets.begin()->first;
        int bestD = seqDiff(best, ref);
        for (auto& [k, v] : s.packets)
            if (int d = seqDiff(k, ref); d < bestD) best = k, bestD = d;
        return best;
    };
    if (!s.playing) {
        // buffer de jitter: espera 3 pacotes (60 ms) ou que a fala curta termine de chegar
        if ((int)s.packets.size() < startPackets_ && steadyMs() - s.arrived < 80 + 20 * (startPackets_ - 3)) return false;
        s.playing = true;
        s.expected = earliest();
        s.missing = 0;
        opus_decoder_ctl(s.dec, OPUS_RESET_STATE);
    }
    // descarta o que ficou para trás
    for (auto it = s.packets.begin(); it != s.packets.end();)
        it = seqDiff(it->first, s.expected) < 0 ? s.packets.erase(it) : std::next(it);
    s.pcm.resize(kFrame);
    s.pcmPos = 0;
    auto cur = s.packets.find(s.expected);
    int got = 0;
    if (cur != s.packets.end()) {
        got = opus_decode_float(s.dec, cur->second.data(), (int)cur->second.size(), s.pcm.data(), kFrame, 0);
        s.packets.erase(cur);
        s.missing = 0;
    } else if (!s.packets.empty()) {
        // perdeu este: usa a correção embutida no próximo (FEC) ou inventa um trecho plausível (PLC)
        auto next = s.packets.find((uint16_t)(s.expected + 1));
        if (next != s.packets.end())
            got = opus_decode_float(s.dec, next->second.data(), (int)next->second.size(), s.pcm.data(), kFrame, 1);
        else
            got = opus_decode_float(s.dec, nullptr, 0, s.pcm.data(), kFrame, 0);
        if (++s.missing > 8) { // buraco grande: pula para o que tem
            s.expected = earliest();
            s.missing = 0;
            return nextFrame(s);
        }
    } else if (holdMs_ > 0 && steadyMs() - s.arrived < holdMs_) {
        // a rajada seguinte ainda pode chegar: 20 ms de silêncio sem avançar a sequência
        s.pcm.assign(kFrame, 0.f);
        return true;
    } else {
        s.playing = false; // acabou a fala
        s.pcm.clear();
        return false;
    }
    if (got <= 0) std::fill(s.pcm.begin(), s.pcm.end(), 0.f);
    s.expected++;
    return true;
}

void Mixer::render(float* out, int frames) {
    std::fill(out, out + frames * 2, 0.f);
    std::lock_guard lk(m_);
    for (auto& [id, sp] : sp_) {
        Speaker& s = *sp;
        if (deafened_) {
            s.packets.clear();
            s.playing = false;
            s.pcm.clear();
            continue;
        }
        s.target = s.hasPos ? spatialize(lx_, ly_, lz_, lh_, s.x, s.y, s.z, s.range) : Gains{};
        Gains from = s.cur;
        for (int i = 0; i < frames; i++) {
            if (s.pcmPos >= s.pcm.size() && !nextFrame(s)) break;
            float t = (float)i / frames; // muda o volume suavemente dentro do bloco (sem estalos)
            float gl = from.left + (s.target.left - from.left) * t, gr = from.right + (s.target.right - from.right) * t;
            float v = s.pcm[s.pcmPos++];
            out[i * 2] += v * gl;
            out[i * 2 + 1] += v * gr;
        }
        s.cur = s.target;
    }
    float vol = volume_;
    for (int i = 0; i < frames * 2; i++) {
        float x = out[i] * vol;
        out[i] = x / (1.f + std::fabs(x) * 0.25f); // limitador suave: várias vozes juntas não estouram
    }
}

bool Mixer::talking(uint16_t speaker, int64_t nowMs) {
    std::lock_guard lk(m_);
    auto it = sp_.find(speaker);
    return it != sp_.end() && nowMs - it->second->lastPacket < 300;
}

std::vector<uint16_t> Mixer::speakers(int64_t nowMs) {
    std::lock_guard lk(m_);
    std::vector<uint16_t> v;
    for (auto& [id, s] : sp_)
        if (nowMs - s->lastPacket < 300) v.push_back(id);
    return v;
}

void Mixer::removeSpeaker(uint16_t speaker) {
    std::lock_guard lk(m_);
    sp_.erase(speaker);
}

void Mixer::clear() {
    std::lock_guard lk(m_);
    sp_.clear();
}

void Mixer::prune(int64_t nowMs) {
    std::lock_guard lk(m_);
    for (auto it = sp_.begin(); it != sp_.end();)
        it = nowMs - it->second->lastPacket > 30000 && !it->second->playing ? sp_.erase(it) : std::next(it);
}

} // namespace lvvoice
