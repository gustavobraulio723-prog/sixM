// 6M-chat: lógica sem Windows (testada em online/tests/chat_tests.cpp).
//
// O chat por cima do jogo é uma janela à parte (online/chat/overlay_win.cpp). Ela não entra no
// processo do jogo: conversa com o cliente do 6M (sixm_client.dll) pelos arquivos que ele já usa
// na pasta mods do VODKA:
//   sixm-chat.txt  o cliente reescreve o histórico inteiro (uma mensagem por linha, mais antiga
//                  primeiro, até 100 linhas) a cada mensagem nova (chat.rs / win.rs);
//   sixm-cmd.txt   o cliente lê a primeira linha a cada 500 ms e roda uma vez quando o número é
//                  maior que o último: "N say texto" manda no chat, "N /comando" roda comando.
#pragma once
#include <cstdint>
#include <deque>
#include <string>
#include <vector>

namespace chat6m {

// kMaxChatBytes (online/net/protocol.h) / MAX_CHAT_BYTES (chat.rs)
constexpr size_t kMaxBytes = 200;

// Igual a chat::clean do cliente: tira caracteres de controle, apara espaços, corta em 200 bytes
// sem partir um caractere UTF-8.
inline std::string clean(const std::string& in) {
    std::string out;
    for (size_t i = 0; i < in.size(); i++) {
        unsigned char c = (unsigned char)in[i];
        if (c < 0x20 || c == 0x7F) continue;
        // C1 (U+0080..U+009F) chega como C2 80..C2 9F
        if (c == 0xC2 && i + 1 < in.size() && (unsigned char)in[i + 1] >= 0x80 && (unsigned char)in[i + 1] <= 0x9F) { i++; continue; }
        out += (char)c;
    }
    size_t a = out.find_first_not_of(' '), b = out.find_last_not_of(' ');
    out = a == std::string::npos ? std::string() : out.substr(a, b - a + 1);
    if (out.size() > kMaxBytes) {
        size_t n = kMaxBytes;
        while (n > 0 && ((unsigned char)out[n] & 0xC0) == 0x80) n--;
        out.resize(n);
    }
    return out;
}

// Linhas do sixm-chat.txt (\n ou \r\n), sem as vazias.
inline std::vector<std::string> splitLines(const std::string& text) {
    std::vector<std::string> out;
    size_t p = 0;
    while (p <= text.size()) {
        size_t e = text.find('\n', p);
        if (e == std::string::npos) e = text.size();
        std::string l = text.substr(p, e - p);
        if (!l.empty() && l.back() == '\r') l.pop_back();
        if (!l.empty()) out.push_back(l);
        p = e + 1;
    }
    return out;
}

enum class Kind { Player, Server, Own };

struct Line {
    Kind kind = Kind::Player;
    std::string author; // vazio quando a linha não tem "autor: "
    std::string text;
};

// "Servidor: x" (mensagem do servidor, lv.rs), "> /cmd" (comando que este jogador mandou),
// "Nome: texto" (jogador) ou texto solto (chat:addMessage sem autor).
inline Line parseLine(const std::string& raw) {
    Line l;
    if (raw.rfind("> ", 0) == 0) { l.kind = Kind::Own; l.text = raw.substr(2); return l; }
    size_t c = raw.find(": ");
    if (c != std::string::npos && c > 0 && c <= 40) {
        l.author = raw.substr(0, c);
        l.text = raw.substr(c + 2);
        if (l.author == "Servidor") l.kind = Kind::Server;
    } else {
        l.text = raw;
    }
    return l;
}

// Linha para o sixm-cmd.txt. Comandos ("/x") vão como estão; o resto vai com "say ".
// Vazio quando não há nada para mandar.
inline std::string commandLine(uint64_t seq, const std::string& typed) {
    std::string t = clean(typed);
    if (t.empty() || t == "/") return {};
    return std::to_string(seq) + (t[0] == '/' ? " " : " say ") + t + "\r\n";
}

// Primeiro número do sixm-cmd.txt (0 se não houver).
inline uint64_t seqInFile(const std::string& text) {
    size_t i = 0;
    while (i < text.size() && (text[i] == ' ' || text[i] == '\t')) i++;
    uint64_t v = 0;
    bool any = false;
    for (; i < text.size() && text[i] >= '0' && text[i] <= '9'; i++) {
        any = true;
        if (v > (UINT64_MAX - 9) / 10) return 0;
        v = v * 10 + uint64_t(text[i] - '0');
    }
    return any ? v : 0;
}

// O próximo número precisa ser maior que o do arquivo (o cliente ignora os outros) e que o último
// que mandamos; o relógio em ms deixa crescente entre aberturas do chat.
inline uint64_t nextSeq(uint64_t inFile, uint64_t lastSent, uint64_t nowMs) {
    uint64_t s = nowMs;
    if (s <= inFile) s = inFile + 1;
    if (s <= lastSent) s = lastSent + 1;
    return s;
}

// O cliente só lê a primeira linha a cada 500 ms: as mensagens esperam a vez numa fila.
class Outbox {
public:
    static constexpr uint64_t kGapMs = 700;
    void push(const std::string& typed) {
        std::string t = clean(typed);
        if (!t.empty() && t != "/" && q_.size() < 20) q_.push_back(t);
    }
    // Devolve o texto a escrever agora (e consome), ou vazio se ainda não é a vez.
    std::string due(uint64_t nowMs) {
        if (q_.empty() || (sentAny_ && nowMs < lastMs_ + kGapMs)) return {};
        std::string t = q_.front();
        q_.pop_front();
        lastMs_ = nowMs;
        sentAny_ = true;
        return t;
    }
    size_t pending() const { return q_.size(); }

private:
    std::deque<std::string> q_;
    uint64_t lastMs_ = 0;
    bool sentAny_ = false;
};

// Mensagens já enviadas, para ↑/↓ como no chat do FiveM.
class Recall {
public:
    void add(const std::string& s) {
        if (s.empty()) return;
        if (items_.empty() || items_.back() != s) items_.push_back(s);
        if (items_.size() > 30) items_.erase(items_.begin());
        pos_ = items_.size();
    }
    std::string up(const std::string& current) {
        if (items_.empty()) return current;
        if (pos_ > 0) pos_--;
        return items_[pos_];
    }
    std::string down() {
        if (pos_ + 1 >= items_.size()) { pos_ = items_.size(); return {}; }
        return items_[++pos_];
    }
    void reset() { pos_ = items_.size(); }

private:
    std::vector<std::string> items_;
    size_t pos_ = 0;
};

// Caminho do Windows dentro de uma pasta (sem diferença de maiúsculas, / ou \).
inline bool pathUnder(const std::wstring& path, const std::wstring& dir) {
    if (dir.empty() || path.size() <= dir.size()) return false;
    auto norm = [](wchar_t c) -> wchar_t {
        if (c == L'/') return L'\\';
        if (c >= L'A' && c <= L'Z') return wchar_t(c - L'A' + L'a');
        return c;
    };
    size_t n = dir.size();
    while (n > 0 && (dir[n - 1] == L'\\' || dir[n - 1] == L'/')) n--;
    if (n == 0) return false;
    for (size_t i = 0; i < n; i++)
        if (norm(path[i]) != norm(dir[i])) return false;
    return path.size() > n && norm(path[n]) == L'\\';
}

// Tecla de abrir o chat: "T" (padrão), uma letra, um dígito ou F1..F12. Devolve o código
// virtual-key do Windows, ou 0 se não reconhecer.
inline int parseKey(const std::string& k) {
    if (k.empty()) return 0;
    if (k.size() == 1) {
        char c = k[0];
        if (c >= 'a' && c <= 'z') c = char(c - 'a' + 'A');
        if ((c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9')) return c;
        return 0;
    }
    if ((k[0] == 'F' || k[0] == 'f') && k.size() <= 3) {
        int n = 0;
        for (size_t i = 1; i < k.size(); i++) {
            if (k[i] < '0' || k[i] > '9') return 0;
            n = n * 10 + (k[i] - '0');
        }
        if (n >= 1 && n <= 12) return 0x70 + n - 1; // VK_F1
    }
    return 0;
}

} // namespace chat6m
