#include "protocol.h"

#include <algorithm>

namespace lvnet {

static int16_t qvel(float v) { return (int16_t)std::clamp(std::lround(v * 50.f), -32767L, 32767L); }
static float dqvel(int16_t v) { return v / 50.f; }

EntityState EntityState::from(const PlayerState& p, const std::string& name) {
    EntityState e;
    e.x = p.x;
    e.y = p.y;
    e.z = p.z;
    e.heading = (uint16_t)std::lround(wrapDeg(p.heading) / 360.f * 65536.f);
    e.vx = qvel(p.vx);
    e.vy = qvel(p.vy);
    e.vz = qvel(p.vz);
    e.model = p.model;
    e.anim = p.anim;
    e.flags = p.flags;
    e.name = name;
    return e;
}

PlayerState EntityState::toPlayer() const {
    PlayerState p;
    p.x = x;
    p.y = y;
    p.z = z;
    p.heading = heading / 65536.f * 360.f;
    p.vx = dqvel(vx);
    p.vy = dqvel(vy);
    p.vz = dqvel(vz);
    p.model = model;
    p.anim = anim;
    p.flags = flags;
    return p;
}

bool writeEntityDelta(Writer& w, uint16_t id, const EntityState* base, const EntityState& c, bool withExt) {
    uint8_t m = 0;
    if (!base || base->name != c.name) m |= kName;
    if (!base || base->x != c.x || base->y != c.y || base->z != c.z) m |= kPos;
    if (!base || base->heading != c.heading) m |= kHeading;
    if (!base || base->vx != c.vx || base->vy != c.vy || base->vz != c.vz) m |= kVel;
    if (!base || base->model != c.model) m |= kModel;
    if (!base || base->anim != c.anim || base->flags != c.flags) m |= kAnim;
    if (withExt && (base ? base->ext != c.ext : !c.ext.empty())) m |= kExt;
    if (!m) return false;
    w.u16(id);
    w.u8(m);
    if (m & kName) w.str8(c.name);
    if (m & kPos) { w.f32(c.x); w.f32(c.y); w.f32(c.z); }
    if (m & kHeading) w.u16(c.heading);
    if (m & kVel) { w.i16(c.vx); w.i16(c.vy); w.i16(c.vz); }
    if (m & kModel) w.u32(c.model);
    if (m & kAnim) { w.u16(c.anim); w.u16(c.flags); }
    if (m & kExt) w.str8(c.ext.size() > kMaxExt ? c.ext.substr(0, kMaxExt) : c.ext);
    return true;
}

void writeEntityRemoved(Writer& w, uint16_t id) {
    w.u16(id);
    w.u8(kRemoved);
}

bool readEntityDelta(Reader& r, View& view) {
    uint16_t id = r.u16();
    uint8_t m = r.u8();
    if (!r.ok()) return false;
    if (m & kRemoved) {
        view.erase(id);
        return true;
    }
    auto it = view.find(id);
    if (it == view.end() && !(m & kName)) return false; // entidade nova precisa vir completa
    EntityState& e = view[id];
    if (m & kName) e.name = r.str8();
    if (m & kPos) { e.x = r.f32(); e.y = r.f32(); e.z = r.f32(); }
    if (m & kHeading) e.heading = r.u16();
    if (m & kVel) { e.vx = r.i16(); e.vy = r.i16(); e.vz = r.i16(); }
    if (m & kModel) e.model = r.u32();
    if (m & kAnim) { e.anim = r.u16(); e.flags = r.u16(); }
    if (m & kExt) e.ext = r.str8();
    return r.ok() && std::isfinite(e.x) && std::isfinite(e.y) && std::isfinite(e.z);
}

void writeHeader(Writer& w, uint32_t token) {
    w.u16(kMagic);
    w.u8(kProtocol);
    w.u8(0);
    w.u32(token);
}

bool readHeader(Reader& r, uint32_t& token) {
    uint16_t magic = r.u16();
    uint8_t proto = r.u8();
    r.u8();
    token = r.u32();
    return r.ok() && magic == kMagic && proto == kProtocol;
}

size_t beginMsg(Writer& w, Msg type) {
    w.u8((uint8_t)type);
    size_t at = w.size();
    w.u16(0);
    return at;
}

void endMsg(Writer& w, size_t at) { w.patchU16(at, (uint16_t)(w.size() - at - 2)); }

void writePlayerState(Writer& w, const PlayerState& p) {
    EntityState e = EntityState::from(p, "");
    w.f32(e.x); w.f32(e.y); w.f32(e.z);
    w.u16(e.heading);
    w.i16(e.vx); w.i16(e.vy); w.i16(e.vz);
    w.u32(e.model);
    w.u16(e.anim);
    w.u16(e.flags);
}

PlayerState readPlayerState(Reader& r) {
    EntityState e;
    e.x = r.f32(); e.y = r.f32(); e.z = r.f32();
    e.heading = r.u16();
    e.vx = r.i16(); e.vy = r.i16(); e.vz = r.i16();
    e.model = r.u32();
    e.anim = r.u16();
    e.flags = r.u16();
    return e.toPlayer();
}

} // namespace lvnet
