#pragma once
// Leitura/escrita binária (little-endian) com limites verificados.
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>

namespace lvnet {

class Writer {
public:
    explicit Writer(size_t reserve = 1200) { buf_.reserve(reserve); }
    void u8(uint8_t v) { buf_.push_back(v); }
    void u16(uint16_t v) { raw(&v, 2); }
    void u32(uint32_t v) { raw(&v, 4); }
    void i16(int16_t v) { raw(&v, 2); }
    void f32(float v) { raw(&v, 4); }
    void str8(const std::string& s) {
        size_t n = s.size() > 255 ? 255 : s.size();
        u8((uint8_t)n);
        raw(s.data(), n);
    }
    void str16(const std::string& s) {
        size_t n = s.size() > 4000 ? 4000 : s.size();
        u16((uint16_t)n);
        raw(s.data(), n);
    }
    void raw(const void* p, size_t n) {
        const uint8_t* b = (const uint8_t*)p;
        buf_.insert(buf_.end(), b, b + n);
    }
    void patchU16(size_t at, uint16_t v) { memcpy(&buf_[at], &v, 2); }
    size_t size() const { return buf_.size(); }
    const uint8_t* data() const { return buf_.data(); }
    std::vector<uint8_t>& bytes() { return buf_; }
    void clear() { buf_.clear(); }

private:
    std::vector<uint8_t> buf_;
};

class Reader {
public:
    Reader(const uint8_t* p, size_t n) : p_(p), n_(n) {}
    bool ok() const { return ok_; }
    size_t left() const { return ok_ ? n_ - i_ : 0; }
    uint8_t u8() { uint8_t v = 0; get(&v, 1); return v; }
    uint16_t u16() { uint16_t v = 0; get(&v, 2); return v; }
    uint32_t u32() { uint32_t v = 0; get(&v, 4); return v; }
    int16_t i16() { int16_t v = 0; get(&v, 2); return v; }
    float f32() { float v = 0; get(&v, 4); return v; }
    std::string str8() { size_t n = u8(); return str(n); }
    std::string str16() { size_t n = u16(); return str(n); }
    Reader sub(size_t n) {
        if (!ok_ || n > n_ - i_) { ok_ = false; return Reader(nullptr, 0); }
        Reader r(p_ + i_, n);
        i_ += n;
        return r;
    }
    void skip(size_t n) { if (!ok_ || n > n_ - i_) ok_ = false; else i_ += n; }
    const uint8_t* cursor() const { return p_ + i_; } // o que falta ler (left() bytes)

private:
    void get(void* out, size_t n) {
        if (!ok_ || n > n_ - i_) { ok_ = false; return; }
        memcpy(out, p_ + i_, n);
        i_ += n;
    }
    std::string str(size_t n) {
        if (!ok_ || n > n_ - i_) { ok_ = false; return {}; }
        std::string s((const char*)p_ + i_, n);
        i_ += n;
        return s;
    }
    const uint8_t* p_;
    size_t n_, i_ = 0;
    bool ok_ = true;
};

} // namespace lvnet
