# Windows (Visual Studio 2022):  cmake -B build -A x64 && cmake --build build --config Release
# Linux (só o servidor/bots):    cmake -B build -DCMAKE_BUILD_TYPE=Release && cmake --build build
cmake_minimum_required(VERSION 3.20)
project(LeonidaVIOnline LANGUAGES CXX)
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

add_executable(leonida-server online/server/main.cpp online/server/server.cpp)
target_include_directories(leonida-server PRIVATE third_party)
target_link_libraries(leonida-server PRIVATE lvnet)

add_executable(leonida-bots online/sim/bots.cpp)
target_link_libraries(leonida-bots PRIVATE lvnet)

add_executable(net_tests online/tests/net_tests.cpp online/server/server.cpp)
target_include_directories(net_tests PRIVATE third_party)
target_link_libraries(net_tests PRIVATE lvnet)

if(NOT WIN32)
  return()
endif()

# ---- launcher e cliente de teste (Windows)
enable_language(RC)
set(IMGUI third_party/imgui)
add_library(imgui STATIC ${IMGUI}/imgui.cpp ${IMGUI}/imgui_draw.cpp ${IMGUI}/imgui_tables.cpp ${IMGUI}/imgui_widgets.cpp
            ${IMGUI}/backends/imgui_impl_win32.cpp ${IMGUI}/backends/imgui_impl_dx11.cpp)
target_include_directories(imgui PUBLIC ${IMGUI} ${IMGUI}/backends)

add_library(lvcore STATIC src/core/common.cpp src/core/net.cpp src/core/launcher.cpp online/net/discord.cpp)
target_include_directories(lvcore PUBLIC src third_party)
target_compile_definitions(lvcore PUBLIC UNICODE _UNICODE _WIN32_WINNT=0x0A00)
target_link_libraries(lvcore PUBLIC winhttp bcrypt ws2_32 ole32 shell32 uuid advapi32)

add_executable(LeonidaVI-Online WIN32 src/main.cpp src/ui.cpp src/art.cpp src/platform.cpp res/app.rc)
target_link_libraries(LeonidaVI-Online PRIVATE lvcore imgui d3d11 dxgi d3dcompiler dwmapi gdi32 imm32 user32)

add_executable(LeonidaClient WIN32 online/sim/viewer.cpp src/art.cpp res/app.rc)
target_include_directories(LeonidaClient PRIVATE src)
target_compile_definitions(LeonidaClient PRIVATE UNICODE _UNICODE)
target_link_libraries(LeonidaClient PRIVATE lvnet imgui d3d11 dxgi d3dcompiler gdi32 imm32 user32 shell32)

foreach(t LeonidaVI-Online LeonidaClient)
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
