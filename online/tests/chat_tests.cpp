// Testes do 6M-chat (chat por cima do jogo): leitura do sixm-chat.txt, linha do sixm-cmd.txt,
// números de sequência, fila de envio, histórico do ↑/↓, pasta do jogo e tecla.
#include "../chat/chat_core.h"

#include <cstdio>
#include <stdexcept>
#include <string>

using namespace chat6m;

static int passed = 0, failed = 0;
#define CHECK(c) do { if (!(c)) throw std::runtime_error("falhou: " #c " (linha " + std::to_string(__LINE__) + ")"); } while (0)
template <class F>
static void test(const char* name, F f) {
    try { f(); passed++; printf("ok   - %s\n", name); }
    catch (const std::exception& e) { failed++; printf("FAIL - %s: %s\n", name, e.what()); }
    fflush(stdout);
}

int main() {
    test("clean: igual ao chat::clean do cliente (controle, espaços, 200 bytes sem partir UTF-8)", [] {
        CHECK(clean("  oi\tgalera\r\n ") == "oigalera");
        CHECK(clean("a\xC2\x85" "b") == "ab"); // U+0085 (C1)
        CHECK(clean("ação") == "ação");
        std::string longo(199, 'x');
        longo += "é"; // 2 bytes: passaria de 200
        CHECK(clean(longo) == std::string(199, 'x'));
        CHECK(clean("   ").empty());
    });

    test("sixm-chat.txt: linhas, autor, servidor e comando próprio", [] {
        auto ls = splitLines("Servidor: oi\r\nBrau: e ai: tudo?\n\n> /car infernus\nsem autor aqui\n");
        CHECK(ls.size() == 4);
        Line s = parseLine(ls[0]);
        CHECK(s.kind == Kind::Server && s.author == "Servidor" && s.text == "oi");
        Line p = parseLine(ls[1]);
        CHECK(p.kind == Kind::Player && p.author == "Brau" && p.text == "e ai: tudo?");
        Line o = parseLine(ls[2]);
        CHECK(o.kind == Kind::Own && o.text == "/car infernus" && o.author.empty());
        Line n = parseLine(ls[3]);
        CHECK(n.kind == Kind::Player && n.author.empty() && n.text == "sem autor aqui");
        CHECK(splitLines("").empty());
    });

    test("sixm-cmd.txt: mensagem vai com say, comando vai direto (formato de cmd.rs)", [] {
        CHECK(commandLine(42, "oi galera") == "42 say oi galera\r\n");
        CHECK(commandLine(43, "/car infernus") == "43 /car infernus\r\n");
        CHECK(commandLine(44, "  ").empty());
        CHECK(commandLine(45, "/").empty());
        CHECK(commandLine(46, "linha\nquebrada") == "46 say linhaquebrada\r\n");
    });

    test("sequência: maior que a do arquivo e que a última enviada", [] {
        CHECK(seqInFile("1700000000000 say velho\r\n") == 1700000000000ULL);
        CHECK(seqInFile("  12 peds") == 12);
        CHECK(seqInFile("") == 0 && seqInFile("abc") == 0);
        CHECK(nextSeq(5, 0, 1000) == 1000);
        CHECK(nextSeq(5000, 0, 1000) == 5001);   // arquivo com número do futuro
        CHECK(nextSeq(5, 1000, 1000) == 1001);   // duas no mesmo ms
    });

    test("fila: o cliente lê a cada 500 ms, então uma por vez com folga", [] {
        Outbox o;
        o.push("um");
        o.push("  ");
        o.push("dois");
        CHECK(o.pending() == 2);
        CHECK(o.due(10000) == "um");
        CHECK(o.due(10100).empty());
        CHECK(o.due(10000 + Outbox::kGapMs) == "dois");
        CHECK(o.due(20000).empty());
    });

    test("↑/↓ volta nas mensagens enviadas", [] {
        Recall r;
        CHECK(r.up("x") == "x");
        r.add("primeira");
        r.add("segunda");
        r.add("segunda");
        CHECK(r.up("") == "segunda");
        CHECK(r.up("") == "primeira");
        CHECK(r.up("") == "primeira");
        CHECK(r.down() == "segunda");
        CHECK(r.down().empty());
    });

    test("pasta do jogo: caminho dentro dela, sem diferença de maiúsculas e barras", [] {
        CHECK(pathUnder(L"C:\\Users\\Ian\\AppData\\Local\\Programs\\6M\\jogo\\vodka.exe", L"c:/users/ian/appdata/local/programs/6m/jogo/"));
        CHECK(!pathUnder(L"C:\\Programs\\6M\\jogo2\\x.exe", L"C:\\Programs\\6M\\jogo"));
        CHECK(!pathUnder(L"C:\\Programs\\6M\\jogo", L"C:\\Programs\\6M\\jogo"));
        CHECK(!pathUnder(L"C:\\x.exe", L""));
    });

    test("tecla: letra, dígito ou F1..F12", [] {
        CHECK(parseKey("T") == 'T' && parseKey("y") == 'Y' && parseKey("5") == '5');
        CHECK(parseKey("F1") == 0x70 && parseKey("f12") == 0x7B);
        CHECK(parseKey("F13") == 0 && parseKey("Enter") == 0 && parseKey("") == 0 && parseKey("?") == 0);
    });

    printf("%d ok, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
