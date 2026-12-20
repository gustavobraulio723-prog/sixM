#pragma once
// Banco de dados embutido do servidor (SQLite), para as bases do FiveM que usam oxmysql / mysql-async.
// Ninguém precisa instalar MariaDB: o arquivo fica junto do servidor. As consultas vêm escritas para MySQL;
// translate() converte o que muda (AUTO_INCREMENT, ON DUPLICATE KEY UPDATE, ENGINE=, KEY dentro da tabela,
// INSERT IGNORE, aspas com barra invertida, IF(), ENUM...) e funções do MySQL são registradas no SQLite.
#include <nlohmann/json.hpp>

#include <string>
#include <vector>

struct sqlite3;

namespace lvserver {

class Database {
public:
    ~Database();
    bool open(const std::string& path, std::string* err);
    bool isOpen() const { return db_ != nullptr; }
    const std::string& path() const { return path_; }

    // Roda uma ou mais instruções (separadas por ';'). params: lista (para '?') ou objeto (para @nome / :nome).
    // Resultado da última instrução: lista de linhas (objetos) se ela devolve linhas;
    // senão {"affectedRows", "insertId", "changedRows"}.
    bool exec(const std::string& sql, const nlohmann::json& params, nlohmann::json& out, std::string& err, std::vector<std::string>* cols = nullptr);

    // MySQL -> SQLite (exposto para os testes). Instruções que não fazem sentido no SQLite (SET NAMES...) somem.
    static std::string translate(const std::string& sql);

private:
    sqlite3* db_ = nullptr;
    std::string path_;
};

} // namespace lvserver
