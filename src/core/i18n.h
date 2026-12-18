#pragma once
// Idiomas do launcher (e do 6M-Setup): inglês (padrão), português (pt-BR) e francês.
// O texto em português escrito no código é a CHAVE: tr("Jogar") devolve "Play" em inglês, "Jouer" em francês.
// A tabela fica em i18n_table.inc ({pt, en, fr}). Chave sem tradução: devolve o próprio texto (nunca vazio).
// Como adicionar um texto: docs/IDIOMAS.md.
#include <initializer_list>
#include <string>

namespace lv {

enum class Lang { En = 0, Pt = 1, Fr = 2 };

Lang lang();
void setLang(Lang l);
// "en", "pt", "pt-BR", "pt_br", "fr", "fr-FR"... (maiúsculas tanto faz). Qualquer outra coisa = inglês.
Lang parseLang(const std::string& code);
const char* langCode(Lang l); // "en" | "pt" | "fr"
inline const char* langCode() { return langCode(lang()); }

// Tradução da chave em português para o idioma atual. "Texto##id" (ImGui) traduz só o texto e mantém o ##id.
// O ponteiro devolvido vale até o fim do programa.
const char* tr(const char* pt);
std::string tr(const std::string& pt);
// Com parâmetros: tr("Erro {1} ao abrir {2}", {"5", "x"}). {1}..{9} podem mudar de ordem na tradução.
std::string trf(const char* pt, std::initializer_list<std::string> args);
// A chave existe na tabela (para os testes)?
bool trHas(const char* pt);
// Todas as chaves da tabela (para os testes conferirem en/fr não vazios).
size_t trCount();
bool trEntry(size_t i, const char** pt, const char** en, const char** fr);

} // namespace lv
