#pragma once
// Contas e personagens do servidor (persistência própria, sem depender do save do jogo).
//
// Banco: um arquivo JSON (padrão "accounts.json" ao lado do server.json), gravado de forma atômica
// (escreve "<arquivo>.tmp", depois troca pelo nome final; a versão anterior fica em "<arquivo>.bak").
// A conta é achada pela licença do jogador, mas o arquivo guarda só o SHA-256 dela (vazar o banco
// não entrega as licenças).
//
// Dinheiro e inventário são do servidor: o cliente só pode pedir para listar/criar/carregar/apagar
// personagem e salvar a posição (que o servidor já conhece pelo State). Quem muda dinheiro/itens são
// os comandos do console (e no futuro scripts).
#include <nlohmann/json.hpp>

#include <cstdint>
#include <map>
#include <string>
#include <vector>

namespace lvserver {

struct Character {
    uint32_t id = 0;
    std::string name;
    uint32_t model = 0;          // modelo do ped (valor do adaptador; 0 = o que o jogo usar)
    bool hasPosition = false;    // false = nunca saiu do spawn: o servidor usa um spawnpoint
    float x = 0, y = 0, z = 0, heading = 0;
    int64_t money = 0, bank = 0;
    std::map<std::string, int64_t> inventory; // item -> quantidade (> 0)
    int64_t created = 0, lastPlayed = 0;      // unix (s)
};

struct Account {
    std::string key; // sha256 da licença
    std::string lastName;
    int64_t created = 0, lastSeen = 0;
    std::vector<Character> characters;
};

class AccountStore {
public:
    int maxCharacters = 5;
    int64_t startMoney = 500, startBank = 0;

    // Abre (ou cria vazio). false + err se o arquivo existir e estiver corrompido (tenta o .bak antes).
    bool open(const std::string& path, std::string* err);
    // Grava se houver mudanças (ou sempre, com force). false + err se falhar.
    bool flush(std::string* err, bool force = false);
    bool dirty() const { return dirty_; }
    const std::string& path() const { return path_; }

    static std::string keyOf(const std::string& license);

    // Conta da licença; cria se não existir. Atualiza lastName/lastSeen.
    Account& login(const std::string& license, const std::string& playerName);
    Account* find(const std::string& license);
    size_t accountCount() const { return accounts_.size(); }

    // Operações sobre os personagens de uma conta. Devolvem nullptr/false + err em erro.
    Character* createCharacter(Account& a, const std::string& name, uint32_t model, std::string* err);
    Character* character(Account& a, uint32_t id);
    bool deleteCharacter(Account& a, uint32_t id);
    void savePosition(Character& c, float x, float y, float z, float heading);
    bool addMoney(Character& c, int64_t delta, std::string* err); // não deixa ficar negativo
    bool addItem(Character& c, const std::string& item, int64_t delta, std::string* err);
    void touch() { dirty_ = true; }

    static nlohmann::json toJson(const Character& c);
    static nlohmann::json summary(const Character& c); // para a lista (sem inventário)

private:
    bool load(const std::string& file, std::string* err);
    std::string path_;
    std::map<std::string, Account> accounts_; // por key
    uint32_t nextCharId_ = 1;
    bool dirty_ = false;
};

} // namespace lvserver
