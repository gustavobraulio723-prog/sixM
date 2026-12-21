#include "combat.h"

#include <algorithm>
#include <cmath>

namespace lvserver::combat {

Settings::Settings() {
    // Hashes de arma do jogo NÃO estão medidos (nativa de leitura da arma não verificada no catálogo VISE do repo).
    // Por isso a tabela só tem "desarmado" (0); qualquer outra arma usa `fallback`. O dono do servidor pode
    // preencher "combat.weapons" no server.json quando os hashes forem medidos.
    WeaponSpec fists;
    fists.damage = 8;
    fists.rpm = 150;
    fists.range = 3;
    fists.headMult = 1;
    fists.limbMult = 1;
    weapons[kWeaponUnarmed] = fists;
}

const char* verdictName(Verdict v) {
    switch (v) {
    case Verdict::Miss: return "errou";
    case Verdict::Hit: return "acertou";
    case Verdict::Kill: return "matou";
    case Verdict::Duplicate: return "duplicado";
    case Verdict::ShooterDead: return "atirador morto";
    case Verdict::WrongWeapon: return "arma diferente da que está na mão";
    case Verdict::TooFast: return "cadência acima do permitido";
    case Verdict::BadOrigin: return "tiro de longe da posição do jogador";
    case Verdict::BadDirection: return "direção inválida";
    case Verdict::OutOfRange: return "alvo fora do alcance da arma";
    case Verdict::NotAiming: return "alvo fora da linha do tiro";
    case Verdict::TargetInvalid: return "alvo inválido";
    case Verdict::TargetProtected: return "alvo protegido (acabou de nascer)";
    case Verdict::Disabled: return "combate desligado";
    }
    return "?";
}

static bool finite(const Vec3& v) { return std::isfinite(v.x) && std::isfinite(v.y) && std::isfinite(v.z); }
static float len(const Vec3& v) { return std::sqrt(v.x * v.x + v.y * v.y + v.z * v.z); }
static Vec3 sub(const Vec3& a, const Vec3& b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
static float dot(const Vec3& a, const Vec3& b) { return a.x * b.x + a.y * b.y + a.z * b.z; }

void Combat::join(uint16_t id, int64_t now) {
    Vitals v;
    v.health = s_.maxHealth;
    v.armor = 0;
    v.protectedUntil = now + s_.spawnProtectionMs;
    v_[id] = v;
}

void Combat::leave(uint16_t id) { v_.erase(id); }

Vitals* Combat::get(uint16_t id) {
    auto it = v_.find(id);
    return it == v_.end() ? nullptr : &it->second;
}

const WeaponSpec& Combat::spec(uint32_t weapon) const {
    auto it = s_.weapons.find(weapon);
    return it == s_.weapons.end() ? s_.fallback : it->second;
}

bool Combat::reportLocal(uint16_t id, uint32_t weapon, int health, int armor, int64_t now) {
    Vitals* v = get(id);
    if (!v) return false;
    if (v->weapon != weapon) v->weapon = weapon, v->dirty = true;
    if (v->dead || !s_.enabled) return false;
    // Só QUEDA é aceita: o cliente nunca se cura. Valores negativos = "não sei ler" (nativa desligada).
    if (armor >= 0 && armor < v->armor) v->armor = armor, v->dirty = true;
    if (health >= 0 && health < v->health) {
        v->health = std::max(0, health);
        v->dirty = true;
        if (v->health == 0) {
            // v190: morreu no jogo logo depois de levar tiro: o abate é de quem acertou por último
            bool recente = v->lastAttacker != kNoTarget && v->lastAttacker != id && now - v->lastHitAt <= kCreditMs;
            kill(id, recente ? v->lastAttacker : kNoTarget, now);
            return true;
        }
    }
    return false;
}

ShotResult Combat::shoot(uint16_t shooter, const Shot& shot, const Vec3& shooterPos, const Vec3* targetPos, int64_t now,
                         float extraTol) {
    ShotResult res;
    auto verdict = [&](Verdict vd) {
        res.verdict = vd;
        if (isViolation(vd))
            if (Vitals* sv = get(shooter)) sv->violations++;
        return res;
    };
    if (!s_.enabled) return verdict(Verdict::Disabled);
    Vitals* sv = get(shooter);
    if (!sv) return verdict(Verdict::TargetInvalid);
    if (now - sv->violationDecayAt >= 10000) {
        sv->violations = std::max(0, sv->violations - (int)std::min<int64_t>(1000, (now - sv->violationDecayAt) / 10000));
        sv->violationDecayAt = now;
    }
    if (sv->hasShot && (uint16_t)(shot.seq - sv->lastShotSeq) - 1u >= 0x7FFFu) return verdict(Verdict::Duplicate); // velho ou repetido
    if (sv->dead) return verdict(Verdict::ShooterDead);
    // v200: troca de arma (AK <-> M4): o tiro chega antes do aviso da arma nova e era recusado como "arma diferente",
    // somando para o kick "Tiros inválidos". A arma também vem do cliente no aviso, então o tiro vale como aviso.
    if (shot.weapon != sv->weapon) sv->weapon = shot.weapon, sv->dirty = true;
    if (!finite(shot.origin) || !finite(shot.dir) || len(shot.dir) < 1e-3f) return verdict(Verdict::BadDirection);

    // cadência: balde que enche a rpm*folga por minuto, no máximo 2 tiros guardados
    const WeaponSpec& w = spec(shot.weapon);
    double perMs = std::max(1.f, w.rpm) / s_.cadenceSlack / 60000.0;
    if (sv->hasShot) sv->shotTokens = std::min(2.0, sv->shotTokens + (now - sv->lastShotAt) * perMs);
    if (sv->shotTokens < 1.0) return verdict(Verdict::TooFast);
    if (len(sub(shot.origin, shooterPos)) > s_.originTolerance + extraTol) return verdict(Verdict::BadOrigin);
    sv->shotTokens -= 1.0;
    sv->lastShotAt = now;
    sv->lastShotSeq = shot.seq;
    sv->hasShot = true;

    if (shot.target == kNoTarget) return verdict(Verdict::Miss);
    Vitals* tv = get(shot.target);
    if (!tv || shot.target == shooter || tv->dead || !targetPos) return verdict(Verdict::TargetInvalid);
    Vec3 to = sub(*targetPos, shot.origin);
    float dist = len(to);
    if (dist > w.range + extraTol) return verdict(Verdict::OutOfRange);
    // distância do alvo à reta do tiro (só para frente)
    float dl = len(shot.dir);
    Vec3 d{shot.dir.x / dl, shot.dir.y / dl, shot.dir.z / dl};
    float along = dot(to, d);
    float perp2 = std::max(0.f, dist * dist - along * along);
    float tol = s_.aimTolerance + extraTol;
    if (along < -tol || perp2 > tol * tol) return verdict(Verdict::NotAiming);
    if (now < tv->protectedUntil) return verdict(Verdict::TargetProtected);

    float mult = shot.zone == Zone::Head ? w.headMult : shot.zone == Zone::Limb ? w.limbMult : 1.f;
    float dmg = std::min(s_.maxDamagePerShot, w.damage * std::max(1, w.pellets) * mult);
    bool killed = applyDamage(shot.target, shooter, dmg, now, &res);
    res.verdict = killed ? Verdict::Kill : Verdict::Hit;
    return res;
}

bool Combat::applyDamage(uint16_t victim, uint16_t attacker, float amount, int64_t now, ShotResult* out) {
    Vitals* v = get(victim);
    if (!v || v->dead || !(amount > 0)) return false;
    int dmg = (int)std::lround(std::min(amount, 100000.f));
    // colete absorve primeiro, o resto vai para a vida
    int a = std::min(v->armor, dmg);
    int h = std::min(v->health, dmg - a);
    v->armor -= a;
    v->health -= h;
    v->dirty = true;
    if (attacker != victim && attacker != kNoTarget) v->lastAttacker = attacker, v->lastHitAt = now;
    if (out) out->damage = a + h, out->armorDamage = a, out->healthDamage = h;
    if (v->health <= 0) {
        kill(victim, attacker, now);
        return true;
    }
    return false;
}

void Combat::setHealth(uint16_t id, int health) {
    if (Vitals* v = get(id); v && !v->dead) {
        v->health = std::clamp(health, 1, s_.maxHealth);
        v->dirty = true;
    }
}

void Combat::setArmor(uint16_t id, int armor) {
    if (Vitals* v = get(id)) {
        v->armor = std::clamp(armor, 0, s_.maxArmor);
        v->dirty = true;
    }
}

void Combat::kill(uint16_t id, uint16_t killer, int64_t now) {
    Vitals* v = get(id);
    if (!v || v->dead) return;
    v->health = 0;
    v->armor = 0;
    v->dead = true;
    v->killer = killer;
    v->diedAt = now;
    v->respawnAt = now + s_.respawnMs;
    v->dirty = true;
}

void Combat::respawn(uint16_t id, int64_t now) {
    Vitals* v = get(id);
    if (!v) return;
    v->dead = false;
    v->health = s_.maxHealth;
    v->armor = 0;
    v->killer = kNoTarget;
    v->lastAttacker = kNoTarget;
    v->protectedUntil = now + s_.spawnProtectionMs;
    v->shotTokens = 2;
    v->dirty = true;
}

} // namespace lvserver::combat
