#pragma once
// Console F8 no estilo do FiveM: desce do topo da tela, mostra o log e aceita comandos
// (connect ip:porta, disconnect, quit, comandos dos scripts…). Usado no launcher e no cliente.
#include "art.h"

#include <imgui.h>

#include <algorithm>
#include <cstring>
#include <deque>
#include <functional>
#include <string>
#include <vector>

namespace art {

class F8Console {
public:
    std::function<void(const std::string&)> onCommand; // linha digitada (sem espaços nas pontas)
    bool open = false;

    void print(const std::string& line, ImU32 color = col::text) {
        size_t start = 0;
        while (start <= line.size()) {
            size_t nl = line.find('\n', start);
            std::string part = line.substr(start, nl == std::string::npos ? std::string::npos : nl - start);
            if (!part.empty() || nl == std::string::npos) lines_.push_back({color, part});
            if (nl == std::string::npos) break;
            start = nl + 1;
        }
        while (lines_.size() > 600) lines_.pop_front();
        scrollDown_ = true;
        ++total_;
    }
    void clear() { lines_.clear(); ++total_; }
    // Para a interface HTML do launcher: contador que muda a cada linha/limpeza e as linhas guardadas (cor, texto).
    unsigned long long total() const { return total_; }
    const std::deque<std::pair<ImU32, std::string>>& lines() const { return lines_; }

    // Chame todo frame. Devolve true se o console está aberto (o resto da tela não deve usar o teclado).
    bool draw(ImVec2 W) {
        if (ImGui::IsKeyPressed(ImGuiKey_F8, false)) {
            open = !open;
            focus_ = open;
        }
        if (!open) return false;
        if (ImGui::IsKeyPressed(ImGuiKey_Escape, false)) {
            open = false;
            return false;
        }
        float h = std::max(W.y * 0.46f, s(260));
        ImGui::SetNextWindowPos(ImVec2(0, 0));
        ImGui::SetNextWindowSize(ImVec2(W.x, h));
        ImGui::PushStyleColor(ImGuiCol_WindowBg, IM_COL32(8, 4, 18, 238));
        ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(s(14), s(10)));
        ImGui::PushStyleVar(ImGuiStyleVar_WindowRounding, 0);
        ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(s(6), s(4)));
        ImGui::Begin("##f8console", nullptr,
                     ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoFocusOnAppearing);
        ImGui::SetWindowFocus();
        ImDrawList* dl = ImGui::GetWindowDrawList();
        dl->AddLine(ImVec2(0, h - 1), ImVec2(W.x, h - 1), col::pink, s(2));
        ImGui::PushFont(F.semiSmall);
        ImGui::TextColored(ImGui::ColorConvertU32ToFloat4(col::pink), "CONSOLE");
        ImGui::SameLine();
        ImGui::TextDisabled("F8 fecha · ↑/↓ histórico · digite help");
        ImGui::PopFont();
        ImGui::Separator();
        ImGui::BeginChild("##log", ImVec2(0, -s(42)));
        ImGui::PushFont(F.sm);
        for (auto& [c, t] : lines_) {
            ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(c));
            ImGui::TextWrapped("%s", t.c_str());
            ImGui::PopStyleColor();
        }
        ImGui::PopFont();
        if (scrollDown_) {
            ImGui::SetScrollHereY(1.f);
            scrollDown_ = false;
        }
        ImGui::EndChild();
        ImGui::PushStyleColor(ImGuiCol_FrameBg, IM_COL32(24, 14, 44, 255));
        ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2(s(10), s(8)));
        ImGui::PushStyleVar(ImGuiStyleVar_FrameRounding, s(8));
        ImGui::SetNextItemWidth(-1);
        if (focus_) {
            ImGui::SetKeyboardFocusHere();
            focus_ = false;
        }
        ImGui::PushFont(F.body);
        // Enter mantém o campo ativo (não perde as teclas digitadas logo depois); o texto enviado é apagado no callback
        bool keep = ImGui::GetIO().ConfigInputTextEnterKeepActive;
        ImGui::GetIO().ConfigInputTextEnterKeepActive = true;
        bool entered = ImGui::InputTextWithHint("##cmd", "connect 26.12.34.56:30120", buf_, sizeof buf_,
                                                ImGuiInputTextFlags_EnterReturnsTrue | ImGuiInputTextFlags_CallbackHistory | ImGuiInputTextFlags_CallbackAlways,
                                                &F8Console::callback, this);
        ImGui::GetIO().ConfigInputTextEnterKeepActive = keep;
        if (!ImGui::IsItemActive() && !entered) focus_ = true; // clicou fora: volta o foco
        if (entered) {
            std::string line = buf_;
            submitted_ = line;
            clearPending_ = true;
            while (!line.empty() && line.back() == ' ') line.pop_back();
            while (!line.empty() && line.front() == ' ') line.erase(0, 1);
            if (!line.empty()) {
                print("> " + line, col::cyan);
                if (hist_.empty() || hist_.back() != line) hist_.push_back(line);
                histPos_ = -1;
                if (line == "clear" || line == "cls") clear();
                else if (onCommand) onCommand(line);
            }
        }
        ImGui::PopFont();
        ImGui::PopStyleVar(2);
        ImGui::PopStyleColor();
        ImGui::End();
        ImGui::PopStyleVar(3);
        ImGui::PopStyleColor();
        return true;
    }

private:
    static int callback(ImGuiInputTextCallbackData* d) {
        auto* c = (F8Console*)d->UserData;
        if (d->EventFlag == ImGuiInputTextFlags_CallbackAlways) {
            if (c->clearPending_) {
                if (std::string(d->Buf, d->BufTextLen) == c->submitted_) d->DeleteChars(0, d->BufTextLen);
                c->clearPending_ = false;
            }
            return 0;
        }
        if (c->hist_.empty()) return 0;
        if (d->EventKey == ImGuiKey_UpArrow) c->histPos_ = c->histPos_ < 0 ? (int)c->hist_.size() - 1 : std::max(0, c->histPos_ - 1);
        else if (d->EventKey == ImGuiKey_DownArrow) c->histPos_ = c->histPos_ < 0 ? -1 : c->histPos_ + 1 >= (int)c->hist_.size() ? -1 : c->histPos_ + 1;
        d->DeleteChars(0, d->BufTextLen);
        if (c->histPos_ >= 0) d->InsertChars(0, c->hist_[c->histPos_].c_str());
        return 0;
    }
    std::deque<std::pair<ImU32, std::string>> lines_;
    unsigned long long total_ = 0;
    std::vector<std::string> hist_;
    int histPos_ = -1;
    char buf_[256] = "";
    bool focus_ = false, scrollDown_ = false, clearPending_ = false;
    std::string submitted_;
};

} // namespace art
