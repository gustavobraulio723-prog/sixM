#pragma once
// Administração do servidor: grupos e permissões (estilo ACE do FiveM), bans com duração,
// whitelist, senha do servidor, login de admin e log de auditoria.
//
// Identificadores de um jogador (o que dá para banir / colocar na whitelist / dar grupo):
//   "ip:1.2.3.4"  — endereço de onde ele conectou (o mais confiável que existe hoje)
//   "name:Fulano" — nome escolhido no cliente (qualquer um escolhe qualquer nome: fraco)
// Não existe conta/licença ainda; quando existir, basta acrescentar "license:…" em identifiersOf().
//
// Permissões: "command.kick", "command.ban", "*" (tudo), "command.*" (prefixo), "-command.ban" (nega).
// A negação vence. Grupos herdam ("inherits"). Todo mundo está no grupo "user".
// Nada aqui é thread-safe: o Server chama tudo com o seu mutex travado.
#include <cstdint>
#include <deque>
#include <map>
#include <set>
#include <string>
#include <vector>

namespace lvserver {

struct AdminGroup {
    std::vector<std::string> inherits;
    std::vector<std::string> permissions;
};

struct Ban {
    int id = 0;
    std::vector<std::string> identifiers;
    std::string name;    // nome do jogador quando foi banido (só informativo)
    std::string reason;
    std::string by;      // quem baniu
    int64_t created = 0; // unix (s)
    int64_t expires = 0; // unix (s); 0 = permanente
};

struct AdminLogin {
    std::string group;
    std::string secretSha256; // sha256 hex do segredo digitado em /login
};

struct AdminConfig {
    std::string password;                       // senha do servidor ("" = aberto)
    bool whitelistEnabled = false;
    std::vector<std::string> whitelist;         // identificadores
    std::map<std::string, AdminGroup> groups;
    std::map<std::string, std::string> principals; // identificador -> grupo
    // estilo FiveM (QBCore: add_principal player.5 qbcore.god): vários grupos por identificador ou "player.N"; só em memória
    std::map<std::string, std::set<std::string>> extraPrincipals;
    std::vector<AdminLogin> logins;
    std::string bansFile = "bans.json";         // "" = só em memória
    std::string auditFile = "audit.log";        // "" = só em memória
    static AdminConfig defaults();
};

// "30s", "15m", "2h", "7d", "1w", "perm"/"permanente"/"0" -> segundos (0 = permanente). -1 se inválido.
int64_t parseDuration(const std::string& s);
std::string formatDuration(int64_t seconds);
bool permissionMatches(const std::string& rule, const std::string& perm);

class Admin {
public:
    void configure(const AdminConfig& cfg);
    const AdminConfig& config() const { return cfg_; }

    // ---- permissões
    std::set<std::string> groupsOf(const std::vector<std::string>& ids, const std::set<std::string>& extra) const;
    bool allowed(const std::set<std::string>& groups, const std::string& perm) const;
    bool hasGroup(const std::string& g) const { return cfg_.groups.count(g) > 0; }
    void setPrincipal(const std::string& identifier, const std::string& group); // group "" remove
    void clearExtraPrincipal(const std::string& who) { cfg_.extraPrincipals.erase(who); } // jogador saiu
    std::set<std::string> groupsOfPrincipal(const std::string& principal) const; // "group.x", "identifier.y", "player.N" ou nome livre
    std::string loginGroup(const std::string& secret) const; // "" se o segredo não bate

    // ---- senha / whitelist
    bool passwordOk(const std::string& given) const;
    void setPassword(const std::string& p) { cfg_.password = p; }
    bool whitelisted(const std::vector<std::string>& ids) const;
    void setWhitelistEnabled(bool on) { cfg_.whitelistEnabled = on; }
    bool whitelistAdd(const std::string& id);
    bool whitelistRemove(const std::string& id);

    // ---- bans (now = unix s)
    const Ban* findBan(const std::vector<std::string>& ids, int64_t now);
    int addBan(Ban b);                      // devolve o id
    bool removeBan(const std::string& idOrIdentifier); // "#3", "3" ou um identificador
    std::vector<Ban> activeBans(int64_t now);
    std::string loadBans();                 // mensagem de erro ou ""
    std::string saveBans();

    // ---- auditoria
    void audit(const std::string& actor, const std::string& action, const std::string& details);
    std::vector<std::string> recentAudit(size_t n) const;

private:
    void collect(const std::string& g, std::set<std::string>& out, int depth) const;
    void purgeExpired(int64_t now);
    AdminConfig cfg_;
    std::vector<Ban> bans_;
    int nextBan_ = 1;
    std::deque<std::string> audit_;
};

} // namespace lvserver
