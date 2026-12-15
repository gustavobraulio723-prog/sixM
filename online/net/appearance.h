#pragma once
// Aparência do personagem (sexo/modelo, rosto, cabelo, roupas por slot, props, tatuagens).
// Modelo de dados independente de offsets. Mesmos bytes que o Rust em
// multiplayer/crates/proto/src/appearance.rs — mantenha os dois iguais.
// O significado de cada slot no GTA VI é DESCONHECIDO (não medido); aqui slot é só um índice.
//
// Formato v1 (little-endian):
//   u8 versão | u8 sexo | u32 modelo
//   rosto: u8 mãe | u8 pai | u8 mixForma | u8 mixPele | u8 n | n * i8 traço
//   cabelo: u16 estilo | u8 cor | u8 mecha
//   u8 n | n * (u8 slot, u16 drawable, u8 textura)   roupas
//   u8 n | n * (u8 slot, u16 drawable, u8 textura)   props
//   u8 n | n * (u32 coleção, u32 overlay)            tatuagens
#include "wire.h"

#include <cstdint>
#include <vector>

namespace lvnet {

struct Appearance {
    static constexpr uint8_t kVersion = 1;
    static constexpr size_t kMaxFeatures = 20, kMaxTattoos = 32;
    static constexpr uint8_t kClothesSlots = 12, kPropSlots = 8, kMixMax = 100;
    static constexpr int kFeatureLimit = 100;

    struct Item { uint8_t slot = 0; uint16_t drawable = 0; uint8_t texture = 0; };
    struct Tattoo { uint32_t collection = 0, overlay = 0; };

    uint8_t sex = 0; // 0 desconhecido, 1 masculino, 2 feminino
    uint32_t model = 0; // 0 = modelo padrão
    uint8_t mother = 0, father = 0, shapeMix = 0, skinMix = 0;
    std::vector<int8_t> features;
    uint16_t hairStyle = 0;
    uint8_t hairColor = 0, hairHighlight = 0;
    std::vector<Item> clothes, props;
    std::vector<Tattoo> tattoos;

    static bool itemsOk(const std::vector<Item>& v, uint8_t max) {
        if (v.size() > max) return false;
        uint32_t seen = 0;
        for (auto& i : v) {
            if (i.slot >= max || (seen & (1u << i.slot))) return false;
            seen |= 1u << i.slot;
        }
        return true;
    }

    bool valid() const {
        if (sex > 2 || shapeMix > kMixMax || skinMix > kMixMax) return false;
        if (features.size() > kMaxFeatures || tattoos.size() > kMaxTattoos) return false;
        for (int8_t f : features) if (f < -kFeatureLimit || f > kFeatureLimit) return false;
        return itemsOk(clothes, kClothesSlots) && itemsOk(props, kPropSlots);
    }

    // Escreve a aparência; recusa (false, nada escrito) se não for válida.
    bool write(Writer& w) const {
        if (!valid()) return false;
        w.u8(kVersion); w.u8(sex); w.u32(model);
        w.u8(mother); w.u8(father); w.u8(shapeMix); w.u8(skinMix);
        w.u8((uint8_t)features.size());
        for (int8_t f : features) w.u8((uint8_t)f);
        w.u16(hairStyle); w.u8(hairColor); w.u8(hairHighlight);
        for (auto* list : {&clothes, &props}) {
            w.u8((uint8_t)list->size());
            for (auto& i : *list) { w.u8(i.slot); w.u16(i.drawable); w.u8(i.texture); }
        }
        w.u8((uint8_t)tattoos.size());
        for (auto& t : tattoos) { w.u32(t.collection); w.u32(t.overlay); }
        return true;
    }

    // Lê exatamente o que resta em r. false se truncado, sobrando bytes ou fora dos limites.
    bool read(Reader& r) {
        Appearance a;
        if (r.u8() != kVersion) return false;
        a.sex = r.u8(); a.model = r.u32();
        a.mother = r.u8(); a.father = r.u8(); a.shapeMix = r.u8(); a.skinMix = r.u8();
        size_t n = r.u8();
        if (!r.ok() || n > kMaxFeatures) return false;
        for (size_t i = 0; i < n; i++) a.features.push_back((int8_t)r.u8());
        a.hairStyle = r.u16(); a.hairColor = r.u8(); a.hairHighlight = r.u8();
        for (auto [list, max] : {std::pair{&a.clothes, kClothesSlots}, std::pair{&a.props, kPropSlots}}) {
            n = r.u8();
            if (!r.ok() || n > max) return false;
            for (size_t i = 0; i < n; i++) {
                Item it; it.slot = r.u8(); it.drawable = r.u16(); it.texture = r.u8();
                list->push_back(it);
            }
        }
        n = r.u8();
        if (!r.ok() || n > kMaxTattoos) return false;
        for (size_t i = 0; i < n; i++) { Tattoo t; t.collection = r.u32(); t.overlay = r.u32(); a.tattoos.push_back(t); }
        if (!r.ok() || r.left() != 0 || !a.valid()) return false;
        *this = std::move(a);
        return true;
    }
};

} // namespace lvnet
