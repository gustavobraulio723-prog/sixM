# Windows (Visual Studio 2022):  cmake -B build -A x64 && cmake --build build --config Release
# Linux (só o servidor/bots):    cmake -B build -DCMAKE_BUILD_TYPE=Release && cmake --build build
cmake_minimum_required(VERSION 3.20)
project(LeonidaVIOnline LANGUAGES C CXX)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(MSVC)
  set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>") # .exe sem depender do VC++ Redistributable
  add_compile_options(/utf-8 /W3 /permissive-)
endif()

# ---- online: rede, servidor, bots e testes (Windows e Linux)
add_library(lvnet STATIC online/net/protocol.cpp online/net/socket.cpp online/net/client.cpp online/net/discord.cpp)
target_include_directories(lvnet PUBLIC online third_party)
find_package(Threads REQUIRED)
target_link_libraries(lvnet PUBLIC Threads::Threads)
if(WIN32)
  target_link_libraries(lvnet PUBLIC ws2_32)
endif()

# Lua 5.4 (compilado como C++: erro de script vira exceção e não pula destrutores) + runtime de scripts
file(GLOB LUA_SRC third_party/lua/*.c)
set_source_files_properties(${LUA_SRC} PROPERTIES LANGUAGE CXX)
add_library(lvscript STATIC ${LUA_SRC} online/script/runtime.cpp)
target_include_directories(lvscript PUBLIC third_party third_party/lua online)
if(MSVC)
  target_compile_options(lvscript PRIVATE /wd4244 /wd4267 /wd4996)
endif()
# SQLite (domínio público): banco embutido do servidor para as bases do FiveM (oxmysql do multiSIX)
add_library(sqlite3 STATIC third_party/sqlite/sqlite3.c)
set_source_files_properties(third_party/sqlite/sqlite3.c PROPERTIES LANGUAGE C)
target_compile_definitions(sqlite3 PUBLIC SQLITE_ENABLE_MATH_FUNCTIONS SQLITE_OMIT_LOAD_EXTENSION SQLITE_THREADSAFE=1)
target_include_directories(sqlite3 PUBLIC third_party/sqlite)
if(NOT WIN32)
  target_link_libraries(sqlite3 PUBLIC ${CMAKE_DL_LIBS} Threads::Threads m)
endif()
add_library(lvserver STATIC online/server/server.cpp online/server/resources.cpp online/server/platform.cpp online/server/accounts.cpp online/server/admin.cpp online/server/combat.cpp online/server/database.cpp)
target_link_libraries(lvserver PUBLIC lvnet lvscript sqlite3)
add_library(lvclientres STATIC online/script/client_resources.cpp)
target_link_libraries(lvclientres PUBLIC lvnet lvscript)

# chat de voz: Opus (C, sem SIMD) + miniaudio (C) + mixer 3D
file(GLOB OPUS_SRC third_party/opus/celt/*.c third_party/opus/silk/*.c third_party/opus/silk/float/*.c third_party/opus/src/*.c)
add_library(opus STATIC ${OPUS_SRC})
target_compile_definitions(opus PRIVATE OPUS_BUILD USE_ALLOCA)
target_include_directories(opus PUBLIC third_party/opus/include PRIVATE third_party/opus/celt third_party/opus/silk third_party/opus/silk/float)
if(MSVC)
  target_compile_options(opus PRIVATE /wd4244 /wd4267 /wd4996 /wd4305)
endif()
add_library(lvvoicebase STATIC online/voice/voice_settings.cpp online/voice/voice_audio.cpp online/voice/miniaudio_impl.c)
target_include_directories(lvvoicebase PUBLIC third_party third_party/miniaudio online)
if(NOT WIN32)
  target_link_libraries(lvvoicebase PUBLIC ${CMAKE_DL_LIBS} m Threads::Threads)
endif()
add_library(lvvoice STATIC online/voice/voice_codec.cpp)
target_link_libraries(lvvoice PUBLIC lvvoicebase opus)

add_executable(leonida-server online/server/main.cpp)
target_link_libraries(leonida-server PRIVATE lvserver)

add_library(lvmaster STATIC online/master/master.cpp)
target_link_libraries(lvmaster PUBLIC lvnet)
add_executable(leonida-master online/master/main.cpp)
target_link_libraries(leonida-master PRIVATE lvmaster)

add_executable(leonida-bots online/sim/bots.cpp)
target_link_libraries(leonida-bots PRIVATE lvnet)

add_executable(net_tests online/tests/net_tests.cpp)
target_link_libraries(net_tests PRIVATE lvserver lvmaster)

add_executable(script_tests online/tests/script_tests.cpp)
target_link_libraries(script_tests PRIVATE lvserver lvclientres)

add_executable(platform_tests online/tests/platform_tests.cpp)
target_link_libraries(platform_tests PRIVATE lvserver)
add_executable(voice_tests online/tests/voice_tests.cpp)
target_link_libraries(voice_tests PRIVATE lvserver lvvoice)
add_executable(authority_tests online/tests/authority_tests.cpp)
target_link_libraries(authority_tests PRIVATE lvserver)
add_executable(base6m_tests online/tests/base6m_tests.cpp)
target_link_libraries(base6m_tests PRIVATE lvserver)
add_executable(baserp_tests online/tests/baserp_tests.cpp)
target_link_libraries(baserp_tests PRIVATE lvserver)
add_executable(chat_tests online/tests/chat_tests.cpp)

if(NOT WIN32)
  return()
endif()

# ---- launcher e cliente de teste (Windows)
enable_language(RC)
set(IMGUI third_party/imgui)
add_library(imgui STATIC ${IMGUI}/imgui.cpp ${IMGUI}/imgui_draw.cpp ${IMGUI}/imgui_tables.cpp ${IMGUI}/imgui_widgets.cpp
            ${IMGUI}/backends/imgui_impl_win32.cpp ${IMGUI}/backends/imgui_impl_dx11.cpp)
target_include_directories(imgui PUBLIC ${IMGUI} ${IMGUI}/backends)

add_library(lvcore STATIC src/core/common.cpp src/core/net.cpp src/core/launcher.cpp src/core/i18n.cpp online/net/discord.cpp)
target_include_directories(lvcore PUBLIC src third_party)
target_compile_definitions(lvcore PUBLIC UNICODE _UNICODE _WIN32_WINNT=0x0A00)
target_link_libraries(lvcore PUBLIC winhttp bcrypt ws2_32 ole32 shell32 uuid advapi32)

add_executable(LeonidaVI-Online WIN32 src/main.cpp src/ui.cpp src/art.cpp src/platform.cpp res/app.rc)
target_link_libraries(LeonidaVI-Online PRIVATE lvcore lvvoicebase imgui d3d11 dxgi d3dcompiler dwmapi gdi32 imm32 user32 windowscodecs ole32 winmm)
set_target_properties(LeonidaVI-Online PROPERTIES OUTPUT_NAME 6M)

add_executable(LeonidaClient WIN32 online/sim/viewer.cpp online/sim/nui_win.cpp src/art.cpp res/app.rc)
target_include_directories(LeonidaClient PRIVATE src third_party/webview2)
target_compile_definitions(LeonidaClient PRIVATE UNICODE _UNICODE)
target_link_libraries(LeonidaClient PRIVATE lvnet lvclientres lvvoice imgui d3d11 dxgi d3dcompiler gdi32 imm32 user32 shell32 dcomp ole32 uuid windowscodecs)
# NUI: o WebView2Loader.dll vai ao lado do LeonidaClient.exe
add_custom_command(TARGET LeonidaClient POST_BUILD COMMAND ${CMAKE_COMMAND} -E copy_if_different
                   ${CMAKE_SOURCE_DIR}/third_party/webview2/x64/WebView2Loader.dll $<TARGET_FILE_DIR:LeonidaClient>)

# chat por cima do jogo (janela à parte; online/chat/overlay_win.cpp)
add_executable(6M-chat WIN32 online/chat/overlay_win.cpp res/chat.rc)
target_compile_definitions(6M-chat PRIVATE UNICODE _UNICODE _WIN32_WINNT=0x0A00)
target_link_libraries(6M-chat PRIVATE gdi32 user32 shell32)

foreach(t LeonidaVI-Online LeonidaClient 6M-chat)
  if(MSVC)
    target_link_options(${t} PRIVATE /MANIFEST:NO) # o manifest (DPI, controles) vem do app.rc
  endif()
  if(MINGW)
    target_link_options(${t} PRIVATE -municode -static -static-libgcc -static-libstdc++)
  endif()
endforeach()

add_executable(lvtests tests/tests.cpp)
target_link_libraries(lvtests PRIVATE lvcore)
add_executable(fakegame tests/fakegame.cpp)
target_compile_definitions(fakegame PRIVATE UNICODE _UNICODE)
target_link_libraries(fakegame PRIVATE shell32)
