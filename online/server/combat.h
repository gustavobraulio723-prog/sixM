#pragma once
// Combate autoritativo: vida, colete, arma na mão, tiro, dano, morte e respawn.
//
// O servidor é o dono da vida e do colete. O cliente só pode:
//  - dizer qual arma está na mão (Msg::Loadout) e, no mesmo pacote, a vida/colete que o JOGO dele mostra
//    (o servidor só aceita QUEDA — dano do ambiente: queda, carro, fogo —, nunca aumento);
//  - avisar um tiro (Msg::Shot) com origem, direção e em quem acertou.
// O servidor confere cadência, distância, mira e dano máximo antes de tirar vida de alguém.
//
// Este arquivo não sabe nada de rede: tempo e posições entram como argumento (testável).
#include <cstdint>
#include <map>
#include <string>

namespace lvserver::combat {

// Arma "desconhecida": o cliente ainda não consegue ler a arma na mão do jogo (nativa não verificada).
constexpr uint32_t kWeaponUnknown = 0xFFFFFFFFu;
constexpr uint32_t kWeaponUnarmed = 0;
constexpr uint16_t kNoTarget = 0xFFFF;

enum class Zone : uint8_t { Body = 0, Head = 1, Limb = 2 };
// v190: crédito do abate para o último que acertou (VI:MP e FasterMP fazem igual: 10 s).
constexpr int64_t kCreditMs = 10000;

struct WeaponSpec {
    float damage = 25;      // por tiro, no corpo
    float rpm = 600;        // cadência máxima (tiros por minuto)
    float range = 150;      // metros
    float headMult = 2.f;   // multiplicador na cabeça
    float limbMult = 0.75f; // braços/pernas
    int pellets = 1;        // espingarda: vários "acertos" contam como um tiro (cadência), dano somado
};

struct Settings {
    bool enabled = true;
    int maxHealth = 200;
    int maxArmor = 100;
    int respawnMs = 5000;
    int spawnProtectionMs = 3000;
    float maxDamagePerShot = 150; // teto absoluto, mesmo com multiplicador
    float originTolerance = 4.f;  // m entre a origem do tiro e a posição do atirador no servidor
    float aimTolerance = 2.5f;    // m entre o raio do tiro e a posição do alvo (hitbox + atraso)
    float cadenceSlack = 0.8f;    // aceita tiros até 20% mais rápidos que o rpm (jitter de rede)
    WeaponSpec fallback;          // arma desconhecida / fora da tabela
    std::map<uint32_t, WeaponSpec> weapons;
    Settings();
};

struct Vec3 {
    float x = 0, y = 0, z = 0;
};

struct Vitals {
    int health = 200, armor = 0;
    uint32_t weapon = kWeaponUnarmed;
    bool dead = false;
    int64_t diedAt = 0, respawnAt = 0, protectedUntil = 0;
    uint16_t killer = kNoTarget;
    // v190: quem acertou por último e quando. Morte informada pelo próprio cliente (o jogo dele zerou a vida: queda,
    // ou a vida do jogo ficou abaixo da do servidor) até kCreditMs depois de um acerto vai para esse atirador.
    uint16_t lastAttacker = kNoTarget;
    int64_t lastHitAt = 0;
    // cadência: "balde" de tiros (permite 2 tiros encostados por causa do jitter)
    double shotTokens = 2;
    int64_t lastShotAt = 0;
    uint16_t lastShotSeq = 0;
    bool hasShot = false;
    int violations = 0;        // tiros recusados; perde 1 a cada 10 s (atraso de rede não vira expulsão)
    int64_t violationDecayAt = 0;
    bool dirty = true; // mudou desde o último envio
};

struct Shot {
    uint16_t seq = 0;
    uint32_t weapon = kWeaponUnarmed;
    Vec3 origin, dir;
    uint16_t target = kNoTarget;
    Zone zone = Zone::Body;
};

enum class Verdict : uint8_t {
    Miss,          // tiro válido que não acertou ninguém
    Hit,           // dano aplicado
    Kill,          // dano aplicado e o alvo morreu
    Duplicate,     // seq repetido (pacote duplicado): ignora sem punir
    ShooterDead,
    WrongWeapon,   // arma diferente da que está na mão
    TooFast,       // cadência acima do permitido
    BadOrigin,     // atirou de longe de onde está
    BadDirection,  // direção inválida (zero / NaN)
    OutOfRange,
    NotAiming,     // o alvo não está perto do raio do tiro
    TargetInvalid, // alvo não existe, é ele mesmo ou já está morto
    TargetProtected,
    Disabled,
};
const char* verdictName(Verdict v);
inline bool isViolation(Verdict v) {
    return v == Verdict::WrongWeapon || v == Verdict::TooFast || v == Verdict::BadOrigin || v == Verdict::BadDirection ||
           v == Verdict::OutOfRange || v == Verdict::NotAiming;
}

struct ShotResult {
    Verdict verdict = Verdict::Miss;
    int damage = 0;        // total tirado (colete + vida)
    int armorDamage = 0, healthDamage = 0;
};

class Combat {
public:
    explicit Combat(Settings s = {}) : s_(std::move(s)) {}
    Settings& settings() { return s_; }
    const Settings& settings() const { return s_; }

    void join(uint16_t id, int64_t now);
    void leave(uint16_t id);
    Vitals* get(uint16_t id);
    const WeaponSpec& spec(uint32_t weapon) const;

    // Msg::Loadout: arma na mão + vida/colete que o jogo do cliente mostra (só queda é aceita).
    // Devolve true se o cliente morreu por dano do ambiente (killer = ninguém).
    bool reportLocal(uint16_t id, uint32_t weapon, int health, int armor, int64_t now);

    // Msg::Shot. shooterPos/targetPos = posições que o servidor conhece; extraTol = folga extra (m) por atraso.
    ShotResult shoot(uint16_t shooter, const Shot& shot, const Vec3& shooterPos, const Vec3* targetPos, int64_t now,
                     float extraTol = 0);

    // Dano direto (scripts/admin). Devolve true se matou.
    bool applyDamage(uint16_t victim, uint16_t attacker, float amount, int64_t now, ShotResult* out = nullptr);
    void setHealth(uint16_t id, int health);
    void setArmor(uint16_t id, int armor);
    void kill(uint16_t id, uint16_t killer, int64_t now);

    // Quem já pode renascer (respawnAt <= now). Não muda nada; chame respawn() para cada um.
    template <class F> void forDueRespawns(int64_t now, F f) {
        for (auto& [id, v] : v_)
            if (v.dead && v.respawnAt <= now) f(id);
    }
    void respawn(uint16_t id, int64_t now);

    const std::map<uint16_t, Vitals>& all() const { return v_; }
    std::map<uint16_t, Vitals>& all() { return v_; }

private:
    Settings s_;
    std::map<uint16_t, Vitals> v_;
};

} // namespace lvserver::combat
