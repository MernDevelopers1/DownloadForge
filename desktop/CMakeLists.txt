cmake_minimum_required(VERSION 3.16)
project(DownloadForgeDesktop VERSION 0.2.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Enable Qt-specific CMake automatic generators
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTORCC ON)
set(CMAKE_AUTOUIC ON)

# Find Qt 6 (Widgets) or fallback to Qt 5
find_package(Qt6 COMPONENTS Widgets Core Gui Network QUIET)
if (Qt6_FOUND)
    message(STATUS "Found Qt6: ${Qt6_VERSION}")
    set(QT_LIBRARIES Qt6::Widgets Qt6::Core Qt6::Gui Qt6::Network)
    find_package(Qt6 COMPONENTS Multimedia QUIET)
    if (TARGET Qt6::Multimedia)
        message(STATUS "Found Qt6::Multimedia - enabling native QSoundEffect")
        add_compile_definitions(HAVE_QT_MULTIMEDIA)
        list(APPEND QT_LIBRARIES Qt6::Multimedia)
    elseif (NOT WIN32)
        message(WARNING "Qt6 Multimedia not found: event sounds are silent on this build. "
                        "Install it (Ubuntu/Debian: qt6-multimedia-dev) and re-run CMake.")
    endif()
    # Linux "Open with...": the desktop portal's application chooser (approved 2026-11-15).
    if (UNIX AND NOT APPLE)
        find_package(Qt6 COMPONENTS DBus QUIET)
        if (TARGET Qt6::DBus)
            add_compile_definitions(HAVE_QT_DBUS)
            list(APPEND QT_LIBRARIES Qt6::DBus)
        endif()
    endif()
else()
    find_package(Qt5 COMPONENTS Widgets Core Gui Network QUIET)
    if (Qt5_FOUND)
        message(STATUS "Found Qt5: ${Qt5_VERSION}")
        set(QT_LIBRARIES Qt5::Widgets Qt5::Core Qt5::Gui Qt5::Network)
    else()
        message(FATAL_ERROR 
            "Neither Qt6 nor Qt5 development libraries were found.\n"
            "Please install Qt6 dev packages on Ubuntu/Debian:\n"
            "  sudo apt install -y qt6-base-dev qt6-tools-dev\n"
            "Or on Arch/Fedora:\n"
            "  sudo pacman -S qt6-base / sudo dnf install qt6-qtbase-devel"
        )
    endif()
endif()

# Include directories
include_directories(
    ${CMAKE_CURRENT_SOURCE_DIR}/include
    ${CMAKE_CURRENT_SOURCE_DIR}/src
    ${CMAKE_CURRENT_SOURCE_DIR}/../include
)

# Source files
# Units without UI dependencies, shared with the unit tests.
set(CORE_SOURCES
    src/AppPaths.cpp
    src/Categories.cpp
    src/IpcProtocol.cpp
    src/DownloadsTableModel.cpp
    src/SoundManager.cpp
    src/EngineSettings.cpp
    src/Autostart.cpp
    src/BrowserIntegration.cpp
    src/UpdateChecker.cpp
    src/DashSelect.cpp
    src/JobOrigin.cpp
)

set(CORE_HEADERS
    include/AppPaths.h
    include/Categories.h
    include/IpcProtocol.h
    include/DownloadsTableModel.h
    include/SoundManager.h
    include/EngineSettings.h
    include/Autostart.h
    include/BrowserIntegration.h
    include/UpdateChecker.h
    include/DashSelect.h
    include/JobOrigin.h
)

set(APP_SOURCES
    src/MainWindow.cpp
    src/ToolbarView.cpp
    src/CategoryTreeView.cpp
    src/DownloadsTableView.cpp
    src/SegmentVisualizerWidget.cpp
    src/AddDownloadDialog.cpp
    src/DownloadStatusDialog.cpp
    src/SchedulerDialog.cpp
    src/PowerActionCountdownDialog.cpp
    src/SiteManagerDialog.cpp
    src/OptionsDialog.cpp
    src/DownloadCompleteDialog.cpp
    src/LinkPickerDialog.cpp
    src/DownloadSubmit.cpp
    src/AppTheme.cpp
    src/BatchDownloadDialog.cpp
    src/DropTargetWindow.cpp
    src/ClipboardMonitor.cpp
    src/SiteGrabberWizard.cpp
    src/PlaylistDialog.cpp
    src/ConnectionBarsWidget.cpp
    src/SpeedChartWidget.cpp
    src/DialogParts.cpp
    src/NoticeDialog.cpp
    src/AboutDialog.cpp
    src/ExtensionSetupDialog.cpp
    src/DownloadRowDelegate.cpp
    src/DiskCard.cpp
)

set(SOURCES
    ${CORE_SOURCES}
    src/main.cpp
    ${APP_SOURCES}
)

set(HEADERS
    include/AppPaths.h
    include/Categories.h
    include/IpcProtocol.h
    include/MainWindow.h
    include/ToolbarView.h
    include/CategoryTreeView.h
    include/DownloadsTableModel.h
    include/DownloadsTableView.h
    include/SegmentVisualizerWidget.h
    include/ConnectionBarsWidget.h
    include/SpeedChartWidget.h
    include/DialogParts.h
    include/NoticeDialog.h
    include/AboutDialog.h
    include/ExtensionSetupDialog.h
    include/DownloadRowDelegate.h
    include/DiskCard.h
    include/AddDownloadDialog.h
    include/DownloadStatusDialog.h
    include/SchedulerDialog.h
    include/PowerActionCountdownDialog.h
    include/SiteManagerDialog.h
    include/OptionsDialog.h
    include/DownloadCompleteDialog.h
    include/LinkPickerDialog.h
    include/SoundManager.h
    include/DownloadSubmit.h
    include/AppTheme.h
    include/ThemeTokens.h
    include/UpdateChecker.h
    include/PlaylistDialog.h
    src/BatchDownloadDialog.h
    src/DropTargetWindow.h
    src/ClipboardMonitor.h
)

# Desktop executable
add_executable(downloadforge-desktop
    ${SOURCES}
    ${HEADERS}
    resources.qrc
)

# Link Rust C-ABI engine library. Local builds use the debug library; release packages (the
# Windows CI job) pass -DDF_RUST_PROFILE=release and the package features (F-10: torrent).
set(DF_RUST_PROFILE "debug" CACHE STRING "Cargo profile of the download-ffi library (debug or release)")
set(DF_RUST_FEATURES "" CACHE STRING "Cargo features for download-ffi, e.g. download-ffi/torrent")
option(DF_BUILD_TESTS "Build the desktop tests (they use POSIX APIs)" ON)
set(DOWNLOADFORGE_LIB_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../target/${DF_RUST_PROFILE}")
set(DF_CARGO_ARGS build -p download-ffi)
if (DF_RUST_PROFILE STREQUAL "release")
    list(APPEND DF_CARGO_ARGS --release)
endif()
if (DF_RUST_FEATURES)
    list(APPEND DF_CARGO_ARGS --features ${DF_RUST_FEATURES})
endif()
if (WIN32)
    # MSVC: link the cdylib's import library. Plain "download_ffi" would pick the staticlib
    # (download_ffi.lib), which does not match the header's dllimport declarations.
    set(DF_ENGINE_LIBS "${DOWNLOADFORGE_LIB_DIR}/download_ffi.dll.lib")
else()
    set(DF_ENGINE_LIBS download_ffi pthread dl m)
endif()
if (MSVC)
    add_compile_options(/utf-8)
endif()

# Always (re)build the Rust cdylib first. `cargo test` does not refresh libdownload_ffi.so, so
# without this the desktop and the ABI test could link a stale library (found at the Phase 2
# review: header said ABI 4, the loaded library said 3). Cargo is a no-op when nothing changed.
find_program(CARGO_EXECUTABLE cargo HINTS "$ENV{HOME}/.cargo/bin" REQUIRED)
add_custom_target(download_ffi_rust ALL
    COMMAND ${CARGO_EXECUTABLE} ${DF_CARGO_ARGS}
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/.."
    COMMENT "Building Rust engine library (download-ffi)"
    USES_TERMINAL
)
add_dependencies(downloadforge-desktop download_ffi_rust)
target_link_directories(downloadforge-desktop PRIVATE ${DOWNLOADFORGE_LIB_DIR})
target_link_libraries(downloadforge-desktop PRIVATE
    ${QT_LIBRARIES}
    ${DF_ENGINE_LIBS}
)
if (WIN32)
    # The installer and its shortcuts start "downloadforge.exe"; no console window.
    set_target_properties(downloadforge-desktop PROPERTIES OUTPUT_NAME downloadforge WIN32_EXECUTABLE TRUE)
endif()

# Configure runtime RPATH so the executable locates libdownload_ffi.so
set_target_properties(downloadforge-desktop PROPERTIES
    BUILD_WITH_INSTALL_RPATH TRUE
    INSTALL_RPATH "$ORIGIN/../../target/debug:$ORIGIN/../lib"
)

# --- Tests (ctest --test-dir desktop/build) ---
if (NOT DF_BUILD_TESTS)
    return()
endif()
enable_testing()
add_executable(test_c_abi ${CMAKE_CURRENT_SOURCE_DIR}/../tests/test_c_abi.cpp)
target_compile_definitions(test_c_abi PRIVATE DF_EXPECTED_VERSION="${PROJECT_VERSION}")
target_link_directories(test_c_abi PRIVATE ${DOWNLOADFORGE_LIB_DIR})
target_link_libraries(test_c_abi PRIVATE download_ffi pthread dl m)
set_target_properties(test_c_abi PROPERTIES BUILD_RPATH "${DOWNLOADFORGE_LIB_DIR}")
add_dependencies(test_c_abi download_ffi_rust)
add_test(NAME c_abi COMMAND test_c_abi)

# Phase 12 review (F-G, F-J): the Linux packaging scripts refuse to ship a fake AppImage or a
# .deb without the app, and the .deb depends on the Qt libraries the app links against.
if (UNIX AND NOT APPLE)
    add_test(NAME packaging_linux
             COMMAND bash ${CMAKE_CURRENT_SOURCE_DIR}/../packaging/linux/tests/packaging_test.sh
                     $<TARGET_FILE:downloadforge-desktop>)
endif()

# Phase 13 (P13-0): the generated theme files match design/tokens.json and every text pair
# reaches 4.5:1 contrast in both themes.
find_package(Python3 COMPONENTS Interpreter QUIET)
if (Python3_Interpreter_FOUND)
    add_test(NAME design_tokens
             COMMAND ${Python3_EXECUTABLE} ${CMAKE_CURRENT_SOURCE_DIR}/../design/generate-tokens.py --check)
endif()

# Phase 13 (P13-1): every icon comes from design/canvas/logo.svg and design/icons/*.svg. The
# generator reads them through Qt's SVG image plugin (qt6-svg-plugins, approved 2026-11-25) and is
# not linked into the app; the outputs are committed. Without the plugin the check is skipped.
add_executable(icon_generator tools/icon_generator.cpp)
target_link_libraries(icon_generator PRIVATE Qt6::Gui)
add_test(NAME icons_generated COMMAND icon_generator ${CMAKE_CURRENT_SOURCE_DIR}/.. --check)
set_tests_properties(icons_generated PROPERTIES SKIP_RETURN_CODE 77)

add_executable(capture_screenshots tests/capture_screenshots.cpp ${CORE_SOURCES} ${APP_SOURCES} ${HEADERS} resources.qrc)
target_link_directories(capture_screenshots PRIVATE ${DOWNLOADFORGE_LIB_DIR})
target_link_libraries(capture_screenshots PRIVATE ${QT_LIBRARIES} download_ffi pthread dl m)
set_target_properties(capture_screenshots PROPERTIES BUILD_RPATH "${DOWNLOADFORGE_LIB_DIR}")
add_dependencies(capture_screenshots download_ffi_rust)

find_package(Qt6 COMPONENTS Test QUIET)
if (Qt6Test_FOUND)
    # Widgets are tested for real (offscreen): dialogs, the table view and the add/focus path.
    add_executable(test_desktop_units tests/test_desktop_units.cpp ${CORE_SOURCES} ${APP_SOURCES} ${HEADERS} resources.qrc)
    target_link_directories(test_desktop_units PRIVATE ${DOWNLOADFORGE_LIB_DIR})
    target_link_libraries(test_desktop_units PRIVATE ${QT_LIBRARIES} Qt6::Test download_ffi pthread dl m)
    set_target_properties(test_desktop_units PROPERTIES BUILD_RPATH "${DOWNLOADFORGE_LIB_DIR}")
    add_dependencies(test_desktop_units download_ffi_rust)
    # P13-0: the colour grep test scans the desktop sources.
    target_compile_definitions(test_desktop_units PRIVATE DF_DESKTOP_DIR="${CMAKE_CURRENT_SOURCE_DIR}")
    add_test(NAME desktop_units COMMAND test_desktop_units)
    set_tests_properties(desktop_units PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen" TIMEOUT 180)
endif()
