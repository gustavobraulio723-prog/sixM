# Compila no Windows (Visual Studio 2022) ou com MinGW-w64.
#   cmake -B build -A x64 && cmake --build build --config Release
cmake_minimum_required(VERSION 3.20)
project(LeonidaVIOnline LANGUAGES CXX RC)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(MSVC)
  set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>") # .exe sem depender do VC++ Redistributable
  add_compile_options(/utf-8 /W3 /permissive-)
endif()

set(IMGUI third_party/imgui)
add_library(imgui STATIC ${IMGUI}/imgui.cpp ${IMGUI}/imgui_draw.cpp ${IMGUI}/imgui_tables.cpp ${IMGUI}/imgui_widgets.cpp
            ${IMGUI}/backends/imgui_impl_win32.cpp ${IMGUI}/backends/imgui_impl_dx11.cpp)
target_include_directories(imgui PUBLIC ${IMGUI} ${IMGUI}/backends)

add_library(lvcore STATIC src/core/common.cpp src/core/net.cpp src/core/launcher.cpp)
target_include_directories(lvcore PUBLIC src third_party)
target_compile_definitions(lvcore PUBLIC UNICODE _UNICODE _WIN32_WINNT=0x0A00)
target_link_libraries(lvcore PUBLIC winhttp bcrypt ws2_32 ole32 shell32 uuid advapi32)

add_executable(LeonidaVI-Online WIN32 src/main.cpp src/ui.cpp src/art.cpp src/platform.cpp res/app.rc)
target_link_libraries(LeonidaVI-Online PRIVATE lvcore imgui d3d11 dxgi d3dcompiler dwmapi gdi32 imm32 user32)
if(MSVC)
  target_link_options(LeonidaVI-Online PRIVATE /MANIFEST:NO) # o manifest (DPI, controles) já vem do app.rc
endif()
if(MINGW)
  target_link_options(LeonidaVI-Online PRIVATE -municode -static -static-libgcc -static-libstdc++)
endif()

add_executable(lvtests tests/tests.cpp)
target_link_libraries(lvtests PRIVATE lvcore)
add_executable(fakegame tests/fakegame.cpp)
target_compile_definitions(fakegame PRIVATE UNICODE _UNICODE)
target_link_libraries(fakegame PRIVATE shell32)
