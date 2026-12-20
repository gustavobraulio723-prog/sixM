// Testes do banco embutido (server/database.cpp): o SQL do MySQL que as bases do FiveM (ZTK, QBCore, ESX...)
// mandam precisa rodar no SQLite com o mesmo resultado. Rode: ./database_tests
#include "../server/database.h"

#include <cstdio>
#include <cstdlib>
#include <ctime>
#include <filesystem>
#include <functional>
#include <memory>
#include <stdexcept>
#include <string>

using json = nlohmann::json;
using lvserver::Database;
namespace fs = std::filesystem;

static int passed = 0, failed = 0;
#define CHECK(c) do { if (!(c)) throw std::runtime_error("falhou: " #c " (linha " + std::to_string(__LINE__) + ")"); } while (0)

static void test(const char* name, const std::function<void()>& fn) {
    try {
        fn();
        passed++;
        std::printf("ok    %s\n", name);
    } catch (std::exception& e) {
        failed++;
        std::printf("FALHA %s: %s\n", name, e.what());
    }
}

struct Db {
    fs::path path;
    std::unique_ptr<Database> db = std::make_unique<Database>();
    explicit Db(const char* name) {
        path = fs::temp_directory_path() / name;
        for (auto s : {"", "-wal", "-shm"}) fs::remove(path.string() + s);
        std::string e;
        if (!db->open(path.string(), &e)) throw std::runtime_error("open: " + e);
    }
    ~Db() {
        db.reset();
        for (auto s : {"", "-wal", "-shm"}) fs::remove(path.string() + s);
    }
    json q(const std::string& sql, const json& p = json::array()) {
        json out;
        std::string err;
        if (!db->exec(sql, p, out, err)) throw std::runtime_error(err + " <- " + sql);
        return out;
    }
    json one(const std::string& sql, const json& p = json::array()) {
        json r = q(sql, p);
        if (!r.is_array() || r.empty()) throw std::runtime_error("sem linhas: " + sql);
        return r[0].begin().value();
    }
};

static std::string localNow() {
    std::time_t t = std::time(nullptr);
    std::tm tm{};
#ifdef _WIN32
    localtime_s(&tm, &t);
#else
    localtime_r(&t, &tm);
#endif
    char b[32];
    std::strftime(b, sizeof b, "%Y-%m-%d %H:%M", &tm);
    return b;
}

int main() {
    test("GREATEST/LEAST viram max/min (ZTK ranking, admin_xp, survival)", [] {
        Db d("sixm_db_t1.sqlite");
        d.q("CREATE TABLE IF NOT EXISTS `r` (`gang` VARCHAR(50) NOT NULL, `count` INT UNSIGNED NOT NULL DEFAULT 0, PRIMARY KEY (`gang`)) ENGINE=InnoDB");
        d.q("INSERT INTO `r` (`gang`, `count`) VALUES ('a', 3)");
        d.q("UPDATE `r` SET `count` = GREATEST(0, CAST(`count` AS SIGNED) - ?) WHERE `gang` = ?", json::array({5, "a"}));
        CHECK(d.one("SELECT `count` FROM `r`") == 0);
        d.q("UPDATE `r` SET `count` = LEAST(`count` + ?, 4294967295) WHERE `gang` = ?", json::array({7, "a"}));
        CHECK(d.one("SELECT `count` FROM `r`") == 7);
        CHECK(d.one("SELECT GREATEST(1, NULL, 3)").is_null());
    });
    test("CAST(x AS SIGNED/UNSIGNED) é inteiro", [] {
        Db d("sixm_db_t2.sqlite");
        CHECK(d.one("SELECT CAST('5.7' AS SIGNED)") == 5);
        CHECK(d.one("SELECT CAST(9.9 AS UNSIGNED INTEGER)") == 9);
    });
    test("FIELD() no ORDER BY (lobby passe/gangvip)", [] {
        Db d("sixm_db_t3.sqlite");
        d.q("CREATE TABLE c (passport INT, tier ENUM('normal','plus') NOT NULL DEFAULT 'normal', credits INT)");
        d.q("INSERT INTO c VALUES (1, 'normal', 1), (1, 'plus', 2)");
        json r = d.q("SELECT `tier` FROM `c` WHERE `passport` = ? ORDER BY FIELD(`tier`, 'plus', 'normal') LIMIT 1", json::array({1}));
        CHECK(r[0]["tier"] == "plus");
        CHECK(d.one("SELECT FIELD('B', 'a', 'b')") == 2);
        CHECK(d.one("SELECT FIELD(3, 1, 2)") == 0);
    });
    test("TIMESTAMPDIFF / TIMESTAMPADD / DATEDIFF (admin, ttk)", [] {
        Db d("sixm_db_t4.sqlite");
        CHECK(d.one("SELECT TIMESTAMPDIFF(DAY, '2024-01-01 10:00:00', '2024-01-03 09:59:59')") == 1);
        CHECK(d.one("SELECT TIMESTAMPDIFF(HOUR, '2024-01-01 10:00:00', '2024-01-01 07:30:00')") == -2);
        CHECK(d.one("SELECT TIMESTAMPDIFF(MONTH, '2024-01-31', '2024-02-29')") == 0);
        CHECK(d.one("SELECT TIMESTAMPDIFF(MONTH, '2024-01-15', '2024-03-15')") == 2);
        CHECK(d.one("SELECT TIMESTAMPDIFF(YEAR, '2020-06-01', '2024-05-31')") == 3);
        CHECK(d.one("SELECT TIMESTAMPDIFF(SECOND, '2024-01-01 00:00:00', '2024-01-01 00:01:01')") == 61);
        CHECK(d.one("SELECT TIMESTAMPDIFF(DAY, NULL, NOW())").is_null());
        CHECK(d.one("SELECT TIMESTAMPDIFF(DAY, IFNULL(NULL, NOW()), NOW())") == 0);
        CHECK(d.one("SELECT TIMESTAMPADD(DAY, 2, '2024-01-01 00:00:00')") == "2024-01-03 00:00:00");
        CHECK(d.one("SELECT DATEDIFF('2024-03-01 23:00:00', '2024-02-28 01:00:00')") == 2);
    });
    test("CURRENT_TIMESTAMP é a hora local, igual ao NOW() (DEFAULT, expressão e DATE_ADD)", [] {
        Db d("sixm_db_t5.sqlite");
        d.q("CREATE TABLE IF NOT EXISTS `p` (`id` INT NOT NULL AUTO_INCREMENT, `n` VARCHAR(10), `created_at` TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, "
            "`expires_at` TIMESTAMP NULL, PRIMARY KEY (`id`)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4");
        d.q("INSERT INTO `p` (`n`, `expires_at`) VALUES ('a', DATE_ADD(CURRENT_TIMESTAMP, INTERVAL ? DAY))", json::array({0}));
        std::string now = localNow();
        CHECK(d.one("SELECT `created_at` FROM `p`").get<std::string>().substr(0, 16) == now);
        CHECK(d.one("SELECT `expires_at` FROM `p`").get<std::string>().substr(0, 16) == now);
        CHECK(d.one("SELECT CURRENT_TIMESTAMP()").get<std::string>().substr(0, 16) == now);
        CHECK(d.one("SELECT NOW()").get<std::string>().substr(0, 16) == now);
        CHECK(d.one("SELECT COUNT(*) FROM `p` WHERE `expires_at` <= NOW()") == 1);
        CHECK(std::llabs(d.one("SELECT UNIX_TIMESTAMP(`created_at`) FROM `p`").get<long long>() - (long long)std::time(nullptr)) < 5);
        CHECK(d.one("SELECT CURRENT_DATE") == now.substr(0, 10));
    });
    test("tabela antiga com DEFAULT CURRENT_TIMESTAMP (UTC) passa para hora local ao abrir", [] {
        fs::path p = fs::temp_directory_path() / "sixm_db_t6.sqlite";
        for (auto s : {"", "-wal", "-shm"}) fs::remove(p.string() + s);
        json out;
        std::string e;
        {
            Database db;
            CHECK(db.open(p.string(), &e));
            CHECK(db.exec("CREATE TABLE x (id INTEGER PRIMARY KEY, a TEXT, t TEXT)", json::array(), out, e));
            // esquema como as versões antigas do tradutor gravavam (tabela vazia: o formato do arquivo não muda)
            CHECK(db.exec("PRAGMA writable_schema = ON", json::array(), out, e));
            CHECK(db.exec("UPDATE sqlite_master SET sql = 'CREATE TABLE x (id INTEGER PRIMARY KEY, a TEXT, t TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)' "
                          "WHERE name = 'x'", json::array(), out, e));
            CHECK(db.exec("PRAGMA schema_version = 50", json::array(), out, e));
            CHECK(db.exec("PRAGMA writable_schema = OFF", json::array(), out, e));
        }
        {
            Database db;
            CHECK(db.open(p.string(), &e));
            CHECK(db.exec("SELECT sql FROM sqlite_master WHERE name = 'x'", json::array(), out, e));
            CHECK(out[0]["sql"].get<std::string>().find("localtime") != std::string::npos);
            CHECK(db.exec("INSERT INTO x (a) VALUES ('z')", json::array(), out, e));
            CHECK(db.exec("SELECT t FROM x", json::array(), out, e));
            CHECK(out[0]["t"].get<std::string>().substr(0, 16) == localNow());
            CHECK(db.exec("PRAGMA integrity_check", json::array(), out, e));
            CHECK(out[0]["integrity_check"] == "ok");
        }
        for (auto s : {"", "-wal", "-shm"}) fs::remove(p.string() + s);
    });
    test("ON UPDATE CURRENT_TIMESTAMP vira gatilho (ranking usa updated_at no desempate)", [] {
        Db d("sixm_db_t7.sqlite");
        d.q("CREATE TABLE IF NOT EXISTS `k` (`id` INT NOT NULL, `kills` INT NOT NULL DEFAULT 0, "
            "`updated_at` TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, PRIMARY KEY (`id`))");
        d.q("INSERT INTO `k` (`id`, `updated_at`) VALUES (1, '2000-01-01 00:00:00'), (2, '2000-01-01 00:00:00')");
        d.q("UPDATE `k` SET `kills` = `kills` + 1 WHERE `id` = 1");
        CHECK(d.one("SELECT `updated_at` FROM `k` WHERE `id` = 1").get<std::string>().substr(0, 16) == localNow());
        CHECK(d.one("SELECT `updated_at` FROM `k` WHERE `id` = 2") == "2000-01-01 00:00:00");
        d.q("UPDATE `k` SET `updated_at` = '2001-01-01 00:00:00' WHERE `id` = 2"); // quem escolhe o valor, fica com ele
        CHECK(d.one("SELECT `updated_at` FROM `k` WHERE `id` = 2") == "2001-01-01 00:00:00");
        // upsert também atualiza; rodar o CREATE de novo não dá erro
        d.q("INSERT INTO `k` (`id`, `kills`) VALUES (2, 1) ON DUPLICATE KEY UPDATE `kills` = `kills` + VALUES(`kills`)");
        CHECK(d.one("SELECT `updated_at` FROM `k` WHERE `id` = 2").get<std::string>().substr(0, 16) == localNow());
        d.q("CREATE TABLE IF NOT EXISTS `k` (`id` INT NOT NULL, `updated_at` TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP)");
        // tabela antiga sem a coluna: o gatilho não entra, mas o CREATE não falha
        d.q("CREATE TABLE IF NOT EXISTS `k` (`id` INT NOT NULL, `outra` TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP)");
        json r = d.q("UPDATE `k` SET `kills` = 5 WHERE `id` = 1");
        CHECK(r["affectedRows"] == 1);
    });
    test("ALTER TABLE ADD COLUMN ... DEFAULT CURRENT_TIMESTAMP (o SQLite recusava)", [] {
        Db d("sixm_db_t8.sqlite");
        d.q("CREATE TABLE `b` (`id` INT NOT NULL, PRIMARY KEY (`id`))");
        d.q("INSERT INTO `b` (`id`) VALUES (1)");
        std::string alter = "ALTER TABLE `b` ADD COLUMN IF NOT EXISTS `created_at` TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP";
        d.q(alter);
        d.q(alter); // de novo: coluna já existe, sem erro e sem mexer nos valores
        CHECK(d.one("SELECT `created_at` FROM `b` WHERE `id` = 1").get<std::string>().substr(0, 16) == localNow());
        d.q("INSERT INTO `b` (`id`) VALUES (2)");
        CHECK(d.one("SELECT `created_at` FROM `b` WHERE `id` = 2").get<std::string>().substr(0, 16) == localNow());
        d.q("UPDATE `b` SET `created_at` = '2000-01-01 00:00:00' WHERE `id` = 1");
        d.q(alter);
        CHECK(d.one("SELECT `created_at` FROM `b` WHERE `id` = 1") == "2000-01-01 00:00:00");
    });
    test("texto compara sem diferenciar maiúsculas (utf8mb4_*_ci), _bin diferencia", [] {
        Db d("sixm_db_t9.sqlite");
        d.q("CREATE TABLE `g` (`id` INT NOT NULL AUTO_INCREMENT, `name` VARCHAR(50) NOT NULL, `code` VARCHAR(10) COLLATE utf8mb4_bin, "
            "`tier` ENUM('a','b'), PRIMARY KEY (`id`), UNIQUE KEY `uq` (`name`)) DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci");
        d.q("INSERT INTO `g` (`name`, `code`, `tier`) VALUES ('Ballas', 'Ab', 'a')");
        CHECK(d.one("SELECT COUNT(*) FROM `g` WHERE `name` = ?", json::array({"BALLAS"})) == 1);
        CHECK(d.one("SELECT COUNT(*) FROM `g` WHERE `tier` = 'A'") == 1);
        CHECK(d.one("SELECT COUNT(*) FROM `g` WHERE `code` = 'ab'") == 0);
        json out;
        std::string err;
        CHECK(!d.db->exec("INSERT INTO `g` (`name`) VALUES ('ballas')", json::array(), out, err)); // UNIQUE como no MySQL
    });
    test("KEY/INDEX viram CREATE INDEX", [] {
        Db d("sixm_db_t10.sqlite");
        d.q("CREATE TABLE IF NOT EXISTS `h` (`id` INT NOT NULL AUTO_INCREMENT, `user_id` INT NOT NULL, `at` INT, PRIMARY KEY (`id`), "
            "KEY `idx_user` (`user_id`), INDEX (`user_id`, `at`)) ENGINE=InnoDB");
        d.q("CREATE TABLE IF NOT EXISTS `h` (`id` INT NOT NULL AUTO_INCREMENT, `user_id` INT NOT NULL, PRIMARY KEY (`id`), KEY `idx_user` (`user_id`))");
        d.q("ALTER TABLE `h` ADD INDEX `idx_at` (`at`)");
        CHECK(d.one("SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND tbl_name = 'h' AND name LIKE 'sixm_i_%'") == 3);
    });
    test("GROUP_CONCAT com SEPARATOR / DISTINCT / ORDER BY", [] {
        Db d("sixm_db_t11.sqlite");
        d.q("CREATE TABLE m (g INT, n TEXT)");
        d.q("INSERT INTO m VALUES (1, 'b'), (1, 'a'), (1, 'a')");
        CHECK(d.one("SELECT GROUP_CONCAT(n ORDER BY n SEPARATOR ';') FROM m") == "a;a;b");
        CHECK(d.one("SELECT GROUP_CONCAT(DISTINCT n ORDER BY n) FROM m") == "a,b");
        CHECK(d.one("SELECT GROUP_CONCAT(DISTINCT n ORDER BY n SEPARATOR ';') FROM m") == "a;b");
        CHECK(d.one("SELECT GROUP_CONCAT(n, '-', g ORDER BY n DESC) FROM m") == "b-1,a-1,a-1");
    });
    test("UPDATE/DELETE ... LIMIT (SQLITE_ENABLE_UPDATE_DELETE_LIMIT)", [] {
        Db d("sixm_db_t12.sqlite");
        d.q("CREATE TABLE l (id INTEGER PRIMARY KEY, v INT)");
        d.q("INSERT INTO l (v) VALUES (1), (1), (1)");
        CHECK(d.q("UPDATE l SET v = 2 WHERE v = 1 LIMIT 1")["affectedRows"] == 1);
        CHECK(d.q("DELETE FROM l WHERE v = 1 ORDER BY id DESC LIMIT 1")["affectedRows"] == 1);
        CHECK(d.one("SELECT COUNT(*) FROM l") == 2);
    });
    test("parâmetros com nil no meio (lista do Lua vira objeto {\"1\",\"3\"}) continuam posicionais", [] {
        Db d("sixm_db_t13.sqlite");
        d.q("CREATE TABLE a (actor INT NOT NULL DEFAULT 0, src INT, action TEXT, target INT NULL, details TEXT)");
        d.q("INSERT INTO a (actor, src, action, target, details) VALUES (?, ?, ?, ?, ?)", json{{"1", 105}, {"2", 1}, {"3", "x"}, {"5", "{}"}});
        json r = d.q("SELECT * FROM a");
        CHECK(r[0]["actor"] == 105 && r[0]["action"] == "x" && r[0]["target"].is_null() && r[0]["details"] == "{}");
        d.q("SELECT * FROM a WHERE actor = @id", json{{"@id", 105}}); // nomes continuam nomes
    });
    std::printf("\n%d ok, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
