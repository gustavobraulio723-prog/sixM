#include "database.h"

#include "sqlite3.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <ctime>
#include <map>
#include <vector>

namespace lvserver {

using json = nlohmann::json;

// ------------------------------------------------------------------ tokens

namespace {

enum class T { Word, Str, Ident, Num, Punct, Space };

struct Tok {
    T t;
    std::string s; // Str: valor já sem aspas e sem escapes; Ident: nome sem crases
};

std::string upper(std::string s) {
    for (auto& c : s) c = (char)std::toupper((unsigned char)c);
    return s;
}

// separa o SQL do MySQL em pedaços; comentários somem; textos viram valor puro
std::vector<Tok> lex(const std::string& in) {
    std::vector<Tok> out;
    size_t i = 0, n = in.size();
    while (i < n) {
        char c = in[i];
        if (std::isspace((unsigned char)c)) {
            while (i < n && std::isspace((unsigned char)in[i])) i++;
            out.push_back({T::Space, " "});
        } else if (c == '#' || (c == '-' && i + 1 < n && in[i + 1] == '-' && (i + 2 >= n || std::isspace((unsigned char)in[i + 2])))) {
            while (i < n && in[i] != '\n') i++;
        } else if (c == '/' && i + 1 < n && in[i + 1] == '*') {
            size_t e = in.find("*/", i + 2);
            i = e == std::string::npos ? n : e + 2;
            out.push_back({T::Space, " "});
        } else if (c == '\'' || c == '"') {
            std::string v;
            i++;
            while (i < n) {
                char d = in[i];
                if (d == '\\' && i + 1 < n) {
                    char e = in[i + 1];
                    switch (e) {
                    case 'n': v += '\n'; break;
                    case 'r': v += '\r'; break;
                    case 't': v += '\t'; break;
                    case '0': v += '\0'; break;
                    case 'Z': v += '\x1a'; break;
                    case '%': v += "\\%"; break;
                    case '_': v += "\\_"; break;
                    default: v += e;
                    }
                    i += 2;
                } else if (d == c) {
                    if (i + 1 < n && in[i + 1] == c) {
                        v += c;
                        i += 2;
                    } else {
                        i++;
                        break;
                    }
                } else {
                    v += d;
                    i++;
                }
            }
            out.push_back({T::Str, v});
        } else if (c == '`') {
            size_t e = in.find('`', i + 1);
            if (e == std::string::npos) e = n;
            out.push_back({T::Ident, in.substr(i + 1, e - i - 1)});
            i = e + 1;
        } else if (std::isalpha((unsigned char)c) || c == '_' || c == '@' || c == '$' || (unsigned char)c >= 0x80 ||
                   (c == ':' && i + 1 < n && (std::isalpha((unsigned char)in[i + 1]) || in[i + 1] == '_'))) {
            size_t s = i++;
            while (i < n && (std::isalnum((unsigned char)in[i]) || in[i] == '_' || in[i] == '$' || (unsigned char)in[i] >= 0x80)) i++;
            out.push_back({T::Word, in.substr(s, i - s)});
        } else if (std::isdigit((unsigned char)c)) {
            size_t s = i;
            while (i < n && (std::isalnum((unsigned char)in[i]) || in[i] == '.')) i++;
            out.push_back({T::Num, in.substr(s, i - s)});
        } else {
            out.push_back({T::Punct, std::string(1, c)});
            i++;
        }
    }
    return out;
}

std::string quoteStr(const std::string& v) {
    std::string o = "'";
    for (char c : v) {
        if (c == '\'') o += "''";
        else o += c;
    }
    return o + "'";
}

std::string quoteIdent(const std::string& v) {
    std::string o = "\"";
    for (char c : v) {
        if (c == '"') o += "\"\"";
        else o += c;
    }
    return o + "\"";
}

std::string emit(const std::vector<Tok>& ts) {
    std::string o;
    for (auto& t : ts) {
        switch (t.t) {
        case T::Str: o += quoteStr(t.s); break;
        case T::Ident: o += quoteIdent(t.s); break;
        default: o += t.s;
        }
    }
    return o;
}

bool isW(const Tok& t, const char* w) { return t.t == T::Word && upper(t.s) == w; }

// índice do próximo token que não é espaço (ou ts.size())
size_t nx(const std::vector<Tok>& ts, size_t i) {
    while (i < ts.size() && ts[i].t == T::Space) i++;
    return i;
}

std::vector<Tok> trim(std::vector<Tok> v) {
    while (!v.empty() && v.back().t == T::Space) v.pop_back();
    size_t a = nx(v, 0);
    return std::vector<Tok>(v.begin() + (long)a, v.end());
}

// divide por vírgulas que estão no nível 0 de parênteses
std::vector<std::vector<Tok>> splitTop(const std::vector<Tok>& ts, size_t a, size_t b) {
    std::vector<std::vector<Tok>> out(1);
    int depth = 0;
    for (size_t i = a; i < b; i++) {
        const Tok& t = ts[i];
        if (t.t == T::Punct && t.s == "(") depth++;
        if (t.t == T::Punct && t.s == ")") depth--;
        if (depth == 0 && t.t == T::Punct && t.s == ",") {
            out.emplace_back();
            continue;
        }
        out.back().push_back(t);
    }
    for (auto& o : out) o = trim(o);
    return out;
}

size_t matchParen(const std::vector<Tok>& ts, size_t open) {
    int depth = 0;
    for (size_t i = open; i < ts.size(); i++) {
        if (ts[i].t == T::Punct && ts[i].s == "(") depth++;
        if (ts[i].t == T::Punct && ts[i].s == ")" && --depth == 0) return i;
    }
    return ts.size();
}

std::string nameOf(const Tok& t) { return t.t == T::Ident ? t.s : t.s; }

std::vector<std::string> colsIn(const std::vector<Tok>& item) {
    std::vector<std::string> cols;
    size_t o = 0;
    while (o < item.size() && !(item[o].t == T::Punct && item[o].s == "(")) o++;
    for (size_t i = o + 1; i < item.size() && !(item[i].t == T::Punct && item[i].s == ")"); i++)
        if (item[i].t == T::Ident || item[i].t == T::Word) {
            cols.push_back(nameOf(item[i]));
            // pula "(10)" de prefixo de índice: KEY x (nome(10))
            size_t j = nx(item, i + 1);
            if (j < item.size() && item[j].t == T::Punct && item[j].s == "(") i = matchParen(item, j);
        }
    return cols;
}

std::vector<Tok> parenList(const std::vector<std::string>& cols) {
    std::vector<Tok> v{{T::Punct, "("}};
    for (size_t i = 0; i < cols.size(); i++) {
        if (i) v.push_back({T::Punct, ","});
        v.push_back({T::Ident, cols[i]});
    }
    v.push_back({T::Punct, ")"});
    return v;
}

// uma definição de coluna do MySQL -> SQLite. auto = tinha AUTO_INCREMENT
std::vector<Tok> column(std::vector<Tok> c, bool& autoInc) {
    std::vector<Tok> o;
    autoInc = false;
    for (size_t i = 0; i < c.size(); i++) {
        const Tok& t = c[i];
        if (t.t == T::Word) {
            std::string u = upper(t.s);
            if (u == "AUTO_INCREMENT") {
                autoInc = true;
                continue;
            }
            if (u == "UNSIGNED" || u == "ZEROFILL" || u == "SIGNED") continue;
            if (u == "COMMENT") { // COMMENT 'texto'
                i = nx(c, i + 1);
                continue;
            }
            if (u == "COLLATE" || u == "CHARSET") { // COLLATE x / COLLATE=x
                i = nx(c, i + 1);
                if (i < c.size() && c[i].t == T::Punct && c[i].s == "=") i = nx(c, i + 1);
                continue;
            }
            if (u == "CHARACTER") { // CHARACTER SET x
                i = nx(c, nx(c, i + 1) + 1);
                continue;
            }
            if (u == "ON") { // ON UPDATE CURRENT_TIMESTAMP[(n)]
                size_t j = nx(c, i + 1);
                if (j < c.size() && isW(c[j], "UPDATE")) {
                    i = nx(c, j + 1);
                    size_t k = nx(c, i + 1);
                    if (k < c.size() && c[k].t == T::Punct && c[k].s == "(") i = matchParen(c, k);
                    continue;
                }
            }
            if ((u == "ENUM" || u == "SET") && !o.empty()) {
                size_t j = nx(c, i + 1);
                if (j < c.size() && c[j].t == T::Punct && c[j].s == "(") {
                    o.push_back({T::Word, "TEXT"});
                    i = matchParen(c, j);
                    continue;
                }
            }
            if (u == "CURRENT_TIMESTAMP" || u == "NOW") {
                size_t j = nx(c, i + 1);
                if (j < c.size() && c[j].t == T::Punct && c[j].s == "(") i = matchParen(c, j);
                o.push_back({T::Word, "CURRENT_TIMESTAMP"});
                continue;
            }
        }
        o.push_back(t);
    }
    if (autoInc) {
        // nome, depois o tipo (com "(11)") vira INTEGER PRIMARY KEY AUTOINCREMENT; tira "PRIMARY KEY" repetido
        std::vector<Tok> r;
        size_t i = nx(o, 0);
        r.push_back(o[i]);
        i = nx(o, i + 1);
        if (i < o.size()) {
            size_t j = nx(o, i + 1);
            if (j < o.size() && o[j].t == T::Punct && o[j].s == "(") i = matchParen(o, j);
            i++;
        }
        r.push_back({T::Space, " "});
        r.push_back({T::Word, "INTEGER PRIMARY KEY AUTOINCREMENT"});
        for (; i < o.size(); i++) {
            if (isW(o[i], "PRIMARY")) {
                i = nx(o, i + 1); // KEY
                continue;
            }
            r.push_back(o[i]);
        }
        return r;
    }
    return o;
}

struct Hints { // vindos de ALTER TABLE no mesmo arquivo (dump do phpMyAdmin/HeidiSQL)
    std::vector<std::string> pk;
    std::vector<std::vector<std::string>> uniques;
    std::string autoCol;
    bool used = false;
};

std::string tableName(const std::vector<Tok>& ts, size_t after) { // nome depois de TABLE [IF NOT EXISTS]
    size_t i = nx(ts, after);
    if (i < ts.size() && isW(ts[i], "IF")) i = nx(ts, nx(ts, nx(ts, i + 1) + 1) + 1);
    if (i >= ts.size()) return "";
    std::string n = nameOf(ts[i]);
    size_t j = nx(ts, i + 1); // banco.tabela
    if (j + 1 < ts.size() && ts[j].t == T::Punct && ts[j].s == ".") n = nameOf(ts[nx(ts, j + 1)]);
    return n;
}

std::vector<Tok> createTable(const std::vector<Tok>& ts, Hints* h = nullptr) {
    size_t open = 0;
    while (open < ts.size() && !(ts[open].t == T::Punct && ts[open].s == "(")) open++;
    if (open >= ts.size()) return ts; // CREATE TABLE x LIKE y / AS SELECT
    size_t close = matchParen(ts, open);
    auto items = splitTop(ts, open + 1, close);
    std::vector<std::vector<Tok>> keep;
    std::string autoCol;
    std::vector<std::string> pk;
    std::vector<std::vector<std::string>> uniques;
    for (auto& it : items) {
        if (it.empty()) continue;
        size_t a = nx(it, 0);
        std::string u = it[a].t == T::Word ? upper(it[a].s) : "";
        if (u == "PRIMARY") {
            pk = colsIn(it);
            continue;
        }
        if (u == "UNIQUE") {
            uniques.push_back(colsIn(it));
            continue;
        }
        if (u == "KEY" || u == "INDEX" || u == "FULLTEXT" || u == "SPATIAL") continue; // índices: só desempenho
        if (u == "CONSTRAINT" || u == "FOREIGN" || u == "CHECK") {
            // CONSTRAINT nome UNIQUE KEY (x) / PRIMARY KEY
            size_t b = nx(it, nx(it, a + 1) + 1);
            if (u == "CONSTRAINT" && b < it.size() && isW(it[b], "UNIQUE")) {
                uniques.push_back(colsIn(it));
                continue;
            }
            if (u == "CONSTRAINT" && b < it.size() && isW(it[b], "PRIMARY")) {
                pk = colsIn(it);
                continue;
            }
            keep.push_back(it);
            continue;
        }
        bool ai = false;
        if (h && !h->autoCol.empty() && nameOf(it[a]) == h->autoCol) { // MODIFY ... AUTO_INCREMENT depois
            auto withAi = it;
            withAi.push_back({T::Space, " "});
            withAi.push_back({T::Word, "AUTO_INCREMENT"});
            auto col = column(withAi, ai);
            autoCol = h->autoCol;
            keep.push_back(col);
            continue;
        }
        auto col = column(it, ai);
        if (ai) autoCol = nameOf(it[a]);
        keep.push_back(col);
    }
    if (h) {
        if (pk.empty()) pk = h->pk;
        for (auto& u : h->uniques) uniques.push_back(u);
        h->used = true;
    }
    if (!pk.empty()) {
        if (!(pk.size() == 1 && pk[0] == autoCol)) {
            if (autoCol.empty()) {
                std::vector<Tok> p{{T::Word, "PRIMARY KEY "}};
                auto l = parenList(pk);
                p.insert(p.end(), l.begin(), l.end());
                keep.push_back(p);
            } else uniques.push_back(pk); // MySQL: AUTO_INCREMENT fora da chave primária; no SQLite a chave fica UNIQUE
        }
    }
    for (auto& u : uniques) {
        if (u.empty() || (u.size() == 1 && u[0] == autoCol)) continue;
        std::vector<Tok> p{{T::Word, "UNIQUE "}};
        auto l = parenList(u);
        p.insert(p.end(), l.begin(), l.end());
        keep.push_back(p);
    }
    std::vector<Tok> o(ts.begin(), ts.begin() + (long)open + 1);
    for (size_t i = 0; i < keep.size(); i++) {
        if (i) o.push_back({T::Punct, ", "});
        o.insert(o.end(), keep[i].begin(), keep[i].end());
    }
    o.push_back({T::Punct, ")"}); // ENGINE=, CHARSET=, AUTO_INCREMENT=... depois do ')' somem
    return o;
}

// partes de um ALTER TABLE que viram parte do CREATE TABLE (dump: cria a tabela crua e depois põe chaves)
void collectHints(const std::vector<Tok>& ts, std::map<std::string, Hints>& hints) {
    size_t i = nx(ts, nx(ts, nx(ts, 0) + 1) + 1);
    if (i >= ts.size()) return;
    std::string t = tableName(ts, nx(ts, 1) + 1);
    for (auto& part : splitTop(ts, i + 1, ts.size())) {
        if (part.empty()) continue;
        size_t a = nx(part, 0), b = nx(part, a + 1);
        if (isW(part[a], "ADD") && b < part.size()) {
            if (isW(part[b], "PRIMARY")) hints[t].pk = colsIn(part);
            else if (isW(part[b], "UNIQUE")) hints[t].uniques.push_back(colsIn(part));
            else if (isW(part[b], "CONSTRAINT")) {
                size_t c = nx(part, nx(part, b + 1) + 1);
                if (c < part.size() && isW(part[c], "PRIMARY")) hints[t].pk = colsIn(part);
                else if (c < part.size() && isW(part[c], "UNIQUE")) hints[t].uniques.push_back(colsIn(part));
            }
        } else if ((isW(part[a], "MODIFY") || isW(part[a], "CHANGE")) && b < part.size()) {
            if (isW(part[b], "COLUMN")) b = nx(part, b + 1);
            for (auto& tk : part)
                if (isW(tk, "AUTO_INCREMENT")) hints[t].autoCol = nameOf(part[b]);
        }
    }
}

// ALTER TABLE t ADD a ..., ADD b ... -> uma instrução por mudança (SQLite só aceita uma)
std::vector<std::vector<Tok>> alterTable(const std::vector<Tok>& ts, const Hints* h) {
    std::vector<std::vector<Tok>> out;
    size_t i = nx(ts, nx(ts, nx(ts, 0) + 1) + 1); // depois de ALTER TABLE
    if (i >= ts.size()) return out;
    std::string tname = tableName(ts, nx(ts, 1) + 1);
    std::vector<Tok> head(ts.begin(), ts.begin() + (long)i + 1); // ALTER TABLE nome
    int idx = 0;
    for (auto& part : splitTop(ts, i + 1, ts.size())) {
        if (part.empty()) continue;
        size_t a = nx(part, 0);
        if (!isW(part[a], "ADD")) continue; // MODIFY/CHANGE/DROP INDEX...: o SQLite não faz; ignorado
        size_t b = nx(part, a + 1);
        if (b < part.size() && (isW(part[b], "UNIQUE") || isW(part[b], "PRIMARY") ||
                                (isW(part[b], "CONSTRAINT") && nx(part, nx(part, b + 1) + 1) < part.size() &&
                                 (isW(part[nx(part, nx(part, b + 1) + 1)], "UNIQUE") || isW(part[nx(part, nx(part, b + 1) + 1)], "PRIMARY"))))) {
            if (h && h->used) continue; // já entrou no CREATE TABLE deste arquivo
            auto cols = colsIn(part);
            if (cols.empty()) continue;
            std::vector<Tok> st{{T::Word, "CREATE UNIQUE INDEX IF NOT EXISTS "}, {T::Ident, "sixm_u_" + tname + "_" + std::to_string(idx++)},
                                {T::Word, " ON "}, {T::Ident, tname}, {T::Space, " "}};
            auto l = parenList(cols);
            st.insert(st.end(), l.begin(), l.end());
            out.push_back(st);
            continue;
        }
        if (b < part.size() && (isW(part[b], "INDEX") || isW(part[b], "KEY") || isW(part[b], "CONSTRAINT") || isW(part[b], "FOREIGN") ||
                                isW(part[b], "FULLTEXT") || isW(part[b], "SPATIAL")))
            continue;
        if (b < part.size() && isW(part[b], "COLUMN")) b = nx(part, b + 1);
        if (b < part.size() && isW(part[b], "IF")) b = nx(part, nx(part, nx(part, b + 1) + 1) + 1); // IF NOT EXISTS
        std::vector<Tok> def(part.begin() + (long)b, part.end());
        // AFTER col / FIRST
        for (size_t k = 0; k < def.size(); k++)
            if (isW(def[k], "AFTER") || isW(def[k], "FIRST")) {
                def.resize(k);
                break;
            }
        bool ai = false;
        def = column(trim(def), ai);
        std::vector<Tok> st = head;
        st.push_back({T::Word, " ADD COLUMN "});
        st.insert(st.end(), def.begin(), def.end());
        out.push_back(st);
    }
    return out;
}

std::vector<Tok> general(const std::vector<Tok>& ts) {
    std::vector<Tok> o;
    bool upsert = false;
    for (size_t i = 0; i < ts.size(); i++) {
        const Tok& t = ts[i];
        if (t.t == T::Word) {
            std::string u = upper(t.s);
            size_t j = nx(ts, i + 1);
            bool call = j < ts.size() && ts[j].t == T::Punct && ts[j].s == "(";
            if (u == "INSERT" && j < ts.size() && isW(ts[j], "IGNORE")) {
                o.push_back({T::Word, "INSERT OR IGNORE"});
                i = j;
                continue;
            }
            if (u == "ON" && j < ts.size() && isW(ts[j], "DUPLICATE")) { // ON DUPLICATE KEY UPDATE
                size_t k = nx(ts, nx(ts, j + 1) + 1);
                o.push_back({T::Word, "ON CONFLICT DO UPDATE SET"});
                i = k;
                upsert = true;
                continue;
            }
            if (upsert && u == "VALUES" && call) { // VALUES(col) -> excluded.col
                size_t c = nx(ts, j + 1), e = matchParen(ts, j);
                if (c < e) {
                    o.push_back({T::Word, "excluded."});
                    o.push_back(ts[c]);
                    i = e;
                    continue;
                }
            }
            if (u == "INFORMATION_SCHEMA" && j + 2 < ts.size() && ts[j].t == T::Punct && ts[j].s == ".") { // checagens de migração
                std::string what = upper(nameOf(ts[nx(ts, j + 1)]));
                if (what == "TABLES") {
                    o.push_back({T::Word, "(SELECT name AS TABLE_NAME, 'main' AS TABLE_SCHEMA, 'BASE TABLE' AS TABLE_TYPE, 'InnoDB' AS ENGINE, 'utf8mb4_unicode_ci' AS TABLE_COLLATION FROM sqlite_master WHERE type = 'table')"});
                    i = nx(ts, j + 1);
                    continue;
                }
                if (what == "COLUMNS") {
                    o.push_back({T::Word, "(SELECT m.name AS TABLE_NAME, 'main' AS TABLE_SCHEMA, p.name AS COLUMN_NAME, p.type AS DATA_TYPE, "
                                          "CASE WHEN p.\"notnull\" THEN 'NO' ELSE 'YES' END AS IS_NULLABLE FROM sqlite_master m JOIN pragma_table_info(m.name) p "
                                          "WHERE m.type = 'table')"});
                    i = nx(ts, j + 1);
                    continue;
                }
            }
            if (u == "TABLE_SCHEMA" && j < ts.size() && ts[j].t == T::Punct && ts[j].s == "=") { // só existe um banco
                size_t v = nx(ts, j + 1);
                if (v < ts.size()) {
                    size_t e = v, w = nx(ts, v + 1);
                    if (w < ts.size() && ts[w].t == T::Punct && ts[w].s == "(") e = matchParen(ts, w); // DATABASE()
                    o.push_back({T::Word, "(1 = 1 OR "}); // o valor continua (um '?' ainda conta na ordem dos parâmetros)
                    for (size_t k = v; k <= e && k < ts.size(); k++) o.push_back(ts[k]);
                    o.push_back({T::Punct, ")"});
                    i = e;
                    continue;
                }
            }
            if (u == "IF" && call) {
                o.push_back({T::Word, "IIF"});
                continue;
            }
            // DATE_ADD(x, INTERVAL n UNIDADE) / DATE_SUB -> datetime(x, (n) || ' unidades') (o n pode ser um '?')
            if ((u == "DATE_ADD" || u == "DATE_SUB" || u == "ADDDATE" || u == "SUBDATE") && call) {
                size_t e = matchParen(ts, j);
                auto parts = splitTop(ts, j + 1, e);
                if (parts.size() == 2) {
                    auto iv = trim(parts[1]);
                    size_t k = nx(iv, 0);
                    if (k < iv.size() && isW(iv[k], "INTERVAL") && iv.size() >= 3) {
                        size_t last = iv.size() - 1;
                        while (last > k && iv[last].t == T::Space) last--;
                        std::string unit = upper(iv[last].s);
                        if (!unit.empty() && unit.back() == 'S') unit.pop_back();
                        std::vector<Tok> n(iv.begin() + (long)k + 1, iv.begin() + (long)last);
                        std::string mod, mul = "1";
                        if (unit == "SECOND") mod = "seconds";
                        else if (unit == "MINUTE") mod = "minutes";
                        else if (unit == "HOUR") mod = "hours";
                        else if (unit == "DAY") mod = "days";
                        else if (unit == "WEEK") mod = "days", mul = "7";
                        else if (unit == "MONTH") mod = "months";
                        else if (unit == "YEAR") mod = "years";
                        if (!mod.empty()) {
                            bool sub = u == "DATE_SUB" || u == "SUBDATE";
                            std::string txt = "datetime(" + emit(general(trim(parts[0]))) + ", (" + (sub ? "-" : "") + "(" + emit(general(trim(n))) +
                                              ") * " + mul + ") || ' " + mod + "')";
                            o.push_back({T::Word, txt});
                            i = e;
                            continue;
                        }
                    }
                }
            }
            if (u == "CURRENT_TIMESTAMP" && call) {
                o.push_back({T::Word, "CURRENT_TIMESTAMP"});
                i = matchParen(ts, j);
                continue;
            }
        }
        o.push_back(t);
    }
    // ON CONFLICT DO UPDATE precisa de um WHERE antes quando é INSERT ... SELECT (ambiguidade do SQLite)
    if (upsert) {
        size_t s = nx(o, 0);
        bool sel = false;
        for (size_t i = s; i < o.size(); i++) {
            if (isW(o[i], "SELECT")) sel = true;
            if (o[i].t == T::Word && upper(o[i].s) == "ON CONFLICT DO UPDATE SET") {
                if (sel) o.insert(o.begin() + (long)i, {T::Word, "WHERE true "});
                break;
            }
        }
    }
    return o;
}

} // namespace

std::string Database::translate(const std::string& sql) {
    auto ts = lex(sql);
    std::vector<std::vector<Tok>> stmts(1);
    for (auto& t : ts) {
        if (t.t == T::Punct && t.s == ";") stmts.emplace_back();
        else stmts.back().push_back(t);
    }
    std::map<std::string, Hints> hints;
    for (auto& raw : stmts) {
        auto st = trim(raw);
        if (st.size() > 2 && isW(st[0], "ALTER") && isW(st[nx(st, 1)], "TABLE")) collectHints(st, hints);
    }
    std::string out;
    for (auto& raw : stmts) {
        auto st = trim(raw);
        if (st.empty()) continue;
        std::string a = upper(st[0].s), b;
        if (size_t j = nx(st, 1); j < st.size()) b = upper(st[j].s);
        std::vector<std::vector<Tok>> res;
        if (a == "SET" || a == "LOCK" || a == "UNLOCK" || a == "USE" || a == "SHOW" || ((a == "CREATE" || a == "DROP" || a == "ALTER") && (b == "DATABASE" || b == "SCHEMA")))
            continue; // não existem no SQLite
        if (a == "START" && b == "TRANSACTION") res.push_back({{T::Word, "BEGIN"}});
        else if (a == "CREATE" && (b == "TABLE" || b == "TEMPORARY")) {
            size_t tk = nx(st, 1); // TABLE (ou TEMPORARY TABLE)
            if (b == "TEMPORARY") tk = nx(st, tk + 1);
            std::string t = tableName(st, tk + 1);
            auto it = hints.find(t);
            res.push_back(general(createTable(st, it == hints.end() ? nullptr : &it->second)));
        } else if (a == "ALTER" && b == "TABLE") {
            std::string t = tableName(st, nx(st, 1) + 1);
            auto it = hints.find(t);
            res = alterTable(st, it == hints.end() ? nullptr : &it->second);
        }
        else res.push_back(general(st));
        for (auto& r : res) out += emit(r) + ";\n";
    }
    return out;
}

// ------------------------------------------------------------------ funções do MySQL no SQLite

static void fnNow(sqlite3_context* c, int, sqlite3_value**) {
    std::time_t t = std::time(nullptr);
    std::tm tm{};
#ifdef _WIN32
    localtime_s(&tm, &t);
#else
    localtime_r(&t, &tm);
#endif
    char b[32];
    std::strftime(b, sizeof b, "%Y-%m-%d %H:%M:%S", &tm);
    sqlite3_result_text(c, b, -1, SQLITE_TRANSIENT);
}

static void fnUnix(sqlite3_context* c, int n, sqlite3_value** v) {
    if (n == 0) return sqlite3_result_int64(c, (sqlite3_int64)std::time(nullptr));
    // UNIX_TIMESTAMP('2024-01-02 03:04:05') usando o próprio SQLite
    sqlite3* db = sqlite3_context_db_handle(c);
    sqlite3_stmt* st = nullptr;
    if (sqlite3_prepare_v2(db, "SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER)", -1, &st, nullptr) == SQLITE_OK) {
        sqlite3_bind_value(st, 1, v[0]);
        if (sqlite3_step(st) == SQLITE_ROW) sqlite3_result_value(c, sqlite3_column_value(st, 0));
        else sqlite3_result_null(c);
        sqlite3_finalize(st);
    } else sqlite3_result_null(c);
}

static void fnFromUnix(sqlite3_context* c, int, sqlite3_value** v) {
    std::time_t t = (std::time_t)sqlite3_value_int64(v[0]);
    std::tm tm{};
#ifdef _WIN32
    localtime_s(&tm, &t);
#else
    localtime_r(&t, &tm);
#endif
    char b[32];
    std::strftime(b, sizeof b, "%Y-%m-%d %H:%M:%S", &tm);
    sqlite3_result_text(c, b, -1, SQLITE_TRANSIENT);
}

static void fnUnquote(sqlite3_context* c, int, sqlite3_value** v) {
    if (sqlite3_value_type(v[0]) != SQLITE_TEXT) return sqlite3_result_value(c, v[0]);
    std::string s((const char*)sqlite3_value_text(v[0]));
    if (s.size() >= 2 && s.front() == '"' && s.back() == '"') {
        json j = json::parse(s, nullptr, false);
        if (j.is_string()) s = j.get<std::string>();
    }
    sqlite3_result_text(c, s.c_str(), (int)s.size(), SQLITE_TRANSIENT);
}

static void fnRand(sqlite3_context* c, int, sqlite3_value**) {
    sqlite3_int64 r;
    sqlite3_randomness(sizeof r, &r);
    sqlite3_result_double(c, (double)((unsigned long long)r >> 11) / 9007199254740992.0);
}

static void fnLastId(sqlite3_context* c, int, sqlite3_value**) { sqlite3_result_int64(c, sqlite3_last_insert_rowid(sqlite3_context_db_handle(c))); }

static void fnJsonValue(sqlite3_context* c, int, sqlite3_value** v) { // JSON_VALUE(doc, caminho) ~ json_extract
    sqlite3* db = sqlite3_context_db_handle(c);
    sqlite3_stmt* st = nullptr;
    if (sqlite3_prepare_v2(db, "SELECT json_extract(?1, ?2)", -1, &st, nullptr) == SQLITE_OK) {
        sqlite3_bind_value(st, 1, v[0]);
        sqlite3_bind_value(st, 2, v[1]);
        if (sqlite3_step(st) == SQLITE_ROW) sqlite3_result_value(c, sqlite3_column_value(st, 0));
        else sqlite3_result_null(c);
        sqlite3_finalize(st);
    } else sqlite3_result_null(c);
}

// DATE_FORMAT(data, '%Y-%m-%d %H:%i:%s') do MySQL -> strftime do SQLite (%i minuto vira %M, %s segundo vira %S...)
static void fnDateFormat(sqlite3_context* c, int, sqlite3_value** v) {
    if (sqlite3_value_type(v[0]) == SQLITE_NULL || sqlite3_value_type(v[1]) == SQLITE_NULL) return sqlite3_result_null(c);
    std::string in((const char*)sqlite3_value_text(v[1])), out;
    for (size_t i = 0; i < in.size(); i++) {
        if (in[i] != '%' || i + 1 >= in.size()) {
            out += in[i];
            continue;
        }
        char f = in[++i];
        switch (f) {
        case 'i': out += "%M"; break;   // minutos
        case 's': out += "%S"; break;   // segundos
        case 'S': out += "%S"; break;
        case 'H': case 'k': out += "%H"; break;
        case 'M': out += "%m"; break;   // MySQL %M = nome do mês: sem nomes no SQLite, vira o número
        case 'c': out += "%m"; break;
        case 'e': out += "%d"; break;
        case 'p': out += (std::string)""; break;
        case 'h': case 'I': out += "%H"; break;
        case 'T': out += "%H:%M:%S"; break;
        default: out += '%'; out += f;   // %Y %m %d %j %w %W %%
        }
    }
    sqlite3* db = sqlite3_context_db_handle(c);
    sqlite3_stmt* st = nullptr;
    if (sqlite3_prepare_v2(db, "SELECT strftime(?1, ?2)", -1, &st, nullptr) == SQLITE_OK) {
        sqlite3_bind_text(st, 1, out.c_str(), -1, SQLITE_TRANSIENT);
        sqlite3_bind_value(st, 2, v[0]);
        if (sqlite3_step(st) == SQLITE_ROW) sqlite3_result_value(c, sqlite3_column_value(st, 0));
        else sqlite3_result_null(c);
        sqlite3_finalize(st);
    } else sqlite3_result_null(c);
}

static void fnCurdate(sqlite3_context* c, int, sqlite3_value**) {
    std::time_t t = std::time(nullptr);
    std::tm tm{};
#ifdef _WIN32
    localtime_s(&tm, &t);
#else
    localtime_r(&t, &tm);
#endif
    char b[16];
    std::strftime(b, sizeof b, "%Y-%m-%d", &tm);
    sqlite3_result_text(c, b, -1, SQLITE_TRANSIENT);
}

// ------------------------------------------------------------------ Database

Database::~Database() {
    if (db_) sqlite3_close(db_);
}

bool Database::open(const std::string& path, std::string* err) {
    if (db_) return true;
    if (sqlite3_open_v2(path.c_str(), &db_, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_FULLMUTEX, nullptr) != SQLITE_OK) {
        if (err) *err = db_ ? sqlite3_errmsg(db_) : "sem memória";
        sqlite3_close(db_);
        db_ = nullptr;
        return false;
    }
    path_ = path;
    sqlite3_busy_timeout(db_, 3000);
    sqlite3_exec(db_, "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;", nullptr, nullptr, nullptr);
    struct F {
        const char* n;
        int a;
        void (*f)(sqlite3_context*, int, sqlite3_value**);
    };
    for (F f : {F{"now", 0, fnNow}, F{"sysdate", 0, fnNow}, F{"unix_timestamp", 0, fnUnix}, F{"unix_timestamp", 1, fnUnix},
                F{"from_unixtime", 1, fnFromUnix}, F{"json_unquote", 1, fnUnquote}, F{"json_value", 2, fnJsonValue}, F{"rand", 0, fnRand},
                F{"last_insert_id", 0, fnLastId}, F{"date_format", 2, fnDateFormat}, F{"curdate", 0, fnCurdate}, F{"current_date", 0, fnCurdate},
                F{"database", 0, [](sqlite3_context* c, int, sqlite3_value**) { sqlite3_result_text(c, "main", -1, SQLITE_STATIC); }}})
        sqlite3_create_function(db_, f.n, f.a, SQLITE_UTF8, nullptr, f.f, nullptr, nullptr);
    return true;
}

static bool bindValue(sqlite3_stmt* st, int idx, const json& v) {
    switch (v.type()) {
    case json::value_t::null: return sqlite3_bind_null(st, idx) == SQLITE_OK;
    case json::value_t::boolean: return sqlite3_bind_int(st, idx, v.get<bool>() ? 1 : 0) == SQLITE_OK;
    case json::value_t::number_integer:
    case json::value_t::number_unsigned: return sqlite3_bind_int64(st, idx, v.get<int64_t>()) == SQLITE_OK;
    case json::value_t::number_float: {
        double d = v.get<double>();
        if (std::floor(d) == d && std::fabs(d) < 9e15) return sqlite3_bind_int64(st, idx, (sqlite3_int64)d) == SQLITE_OK;
        return sqlite3_bind_double(st, idx, d) == SQLITE_OK;
    }
    case json::value_t::string: {
        const auto& s = v.get_ref<const std::string&>();
        return sqlite3_bind_text(st, idx, s.data(), (int)s.size(), SQLITE_TRANSIENT) == SQLITE_OK;
    }
    default: { // tabela: vai como JSON (como no oxmysql)
        std::string s = v.dump();
        return sqlite3_bind_text(st, idx, s.data(), (int)s.size(), SQLITE_TRANSIENT) == SQLITE_OK;
    }
    }
}

bool Database::exec(const std::string& sqlIn, const json& params, json& out, std::string& err, std::vector<std::string>* colsOut) {
    if (!db_) {
        err = "banco não aberto";
        return false;
    }
    std::string sql = translate(sqlIn);
    if (sql.empty()) {
        out = {{"affectedRows", 0}, {"insertId", 0}, {"changedRows", 0}};
        return true;
    }
    const char* p = sql.c_str();
    const char* end = p + sql.size();
    int pos = 0; // '?' já usados (parâmetros em lista atravessam as instruções)
    bool any = false;
    while (p < end) {
        sqlite3_stmt* st = nullptr;
        const char* tail = nullptr;
        if (sqlite3_prepare_v2(db_, p, (int)(end - p), &st, &tail) != SQLITE_OK) {
            std::string m = sqlite3_errmsg(db_);
            // ALTER TABLE ADD COLUMN de algo que já existe (migrações rodando de novo): não é erro
            if (m.find("duplicate column name") != std::string::npos) {
                p = tail && tail > p ? tail : end;
                const char* semi = std::find(p, end, ';');
                p = semi < end ? semi + 1 : end;
                continue;
            }
            err = m + " (SQL: " + std::string(p, std::min<size_t>(200, (size_t)(end - p))) + ")";
            return false;
        }
        p = tail;
        if (!st) continue; // só espaço/comentário
        int n = sqlite3_bind_parameter_count(st);
        for (int i = 1; i <= n; i++) {
            const char* nm = sqlite3_bind_parameter_name(st, i);
            const json* v = nullptr;
            if (!nm || nm[0] == '?') {
                if (params.is_array() && pos < (int)params.size()) v = &params[(size_t)pos];
                pos++;
            } else if (params.is_object()) {
                std::string key = nm, bare = key.substr(1);
                for (const std::string& k : {key, bare, "@" + bare, ":" + bare})
                    if (auto it = params.find(k); it != params.end()) {
                        v = &*it;
                        break;
                    }
            }
            static const json kNull = nullptr;
            bindValue(st, i, v ? *v : kNull);
        }
        int cols = sqlite3_column_count(st);
        json rows = json::array();
        int rc;
        while ((rc = sqlite3_step(st)) == SQLITE_ROW) {
            json row = json::object();
            for (int c = 0; c < cols; c++) {
                const char* name = sqlite3_column_name(st, c);
                switch (sqlite3_column_type(st, c)) {
                case SQLITE_INTEGER: row[name] = (int64_t)sqlite3_column_int64(st, c); break;
                case SQLITE_FLOAT: row[name] = sqlite3_column_double(st, c); break;
                case SQLITE_NULL: row[name] = nullptr; break;
                default: {
                    const char* t = (const char*)sqlite3_column_text(st, c);
                    row[name] = std::string(t ? t : "", (size_t)sqlite3_column_bytes(st, c));
                }
                }
            }
            rows.push_back(std::move(row));
            if (rows.size() > 200000) break;
        }
        if (rc != SQLITE_DONE && rc != SQLITE_ROW) {
            err = sqlite3_errmsg(db_);
            sqlite3_finalize(st);
            return false;
        }
        if (cols > 0) {
            out = std::move(rows);
            if (colsOut) {
                colsOut->clear();
                for (int c = 0; c < cols; c++) colsOut->push_back(sqlite3_column_name(st, c));
            }
        } else {
            if (colsOut) colsOut->clear();
            int ch = sqlite3_changes(db_);
            out = {{"affectedRows", ch}, {"insertId", (int64_t)sqlite3_last_insert_rowid(db_)}, {"changedRows", ch}};
        }
        any = true;
        sqlite3_finalize(st);
    }
    if (!any) out = {{"affectedRows", 0}, {"insertId", 0}, {"changedRows", 0}};
    return true;
}

} // namespace lvserver
