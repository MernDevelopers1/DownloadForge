; ==============================================================================
; DownloadForge Windows NSIS Installer Script
; Mental Model for MERN Developers:
; In Node/React, when distributing an Electron or Tauri app to Windows, tools like
; `electron-builder` or `nsis` generate an `.exe` setup wizard that:
; 1. Unpacks files to `%LOCALAPPDATA%\Programs\DownloadForge` (per-user install)
; 2. Creates desktop and start menu shortcuts
; 3. Writes registry keys so Chrome, Edge, and Firefox can talk to the native host!
; ==============================================================================

!define PRODUCT_NAME "DownloadForge"
!ifndef PRODUCT_VERSION
  !define PRODUCT_VERSION "0.1.0"
!endif
!define PRODUCT_PUBLISHER "DownloadForge Native Team"
!define PRODUCT_WEB_SITE "https://github.com/downloadforge/downloadforge"
!define PRODUCT_DIR_REGKEY "Software\Microsoft\Windows\CurrentVersion\App Paths\downloadforge.exe"
!define PRODUCT_UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"
!define PRODUCT_UNINST_ROOT_KEY "HKCU"

; Per-user install: no UAC elevation required, consistent with HKCU native host registry
RequestExecutionLevel user

SetCompressor /SOLID lzma

; MUI 1.67 compatible
!include "MUI.nsh"
!include "allowed_ids.nsh"

; MUI Settings
!define MUI_ABORTWARNING
!define MUI_ICON "..\..\assets\branding\app-logo.ico"
!define MUI_UNICON "..\..\assets\branding\app-logo.ico"

; Welcome page
!insertmacro MUI_PAGE_WELCOME
; Directory page
!insertmacro MUI_PAGE_DIRECTORY
; Instfiles page
!insertmacro MUI_PAGE_INSTFILES
; Finish page
!define MUI_FINISHPAGE_RUN "$INSTDIR\downloadforge.exe"
!define MUI_FINISHPAGE_SHOWREADME "$INSTDIR\extension\INSTALL-EXTENSION.txt"
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Show how to add the browser extension"
!insertmacro MUI_PAGE_FINISH

; Uninstaller pages
!insertmacro MUI_UNPAGE_INSTFILES

; Language files
!insertmacro MUI_LANGUAGE "English"

Name "${PRODUCT_NAME} ${PRODUCT_VERSION}"
OutFile "..\dist\DownloadForge-Setup-${PRODUCT_VERSION}-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\DownloadForge"
InstallDirRegKey HKCU "${PRODUCT_DIR_REGKEY}" ""
ShowInstDetails show
ShowUnInstDetails show

Section "MainSection" SEC01
  SetOutPath "$INSTDIR"
  SetOverwrite ifnewer

  ; Core binaries. Phase 9 review: every one is required. With /nonfatal the installer built
  ; even without a Windows desktop build, and its "DownloadForge" shortcut then started the
  ; native-messaging bridge (a console host) instead of the app.
  ; Override the folders when building, e.g.
  ;   makensis -DRUST_OUT=..\..\target\x86_64-pc-windows-msvc\release -DDESKTOP_OUT=..\..\desktop\build\Release installer.nsi
  !ifndef RUST_OUT
    !define RUST_OUT "..\..\target\release"
  !endif
  !ifndef DESKTOP_OUT
    !define DESKTOP_OUT "..\..\desktop\build\Release"
  !endif
  File "${RUST_OUT}\downloadforge-bridge.exe"
  File "${RUST_OUT}\download_ffi.dll"
  File "${DESKTOP_OUT}\downloadforge.exe"
  ; Qt runtime next to the app: the Qt DLLs and plugin folders windeployqt put in DESKTOP_OUT
  ; (CI: packaging\dist\win64). Without that step nothing more is found here. CI also stages
  ; yt-dlp.exe and ffmpeg.exe (found next to downloadforge.exe), licenses\ and the unpacked
  ; browser extension in extension\chrome and extension\firefox.
  File /r /x downloadforge.exe /x download_ffi.dll /x downloadforge-bridge.exe "${DESKTOP_OUT}\*.*"

  ; Assets
  SetOutPath "$INSTDIR\assets"
  File /r "..\..\assets\*.*"

  ; Shortcuts
  SetOutPath "$INSTDIR"
  CreateDirectory "$SMPROGRAMS\DownloadForge"
  CreateShortCut "$SMPROGRAMS\DownloadForge\DownloadForge.lnk" "$INSTDIR\downloadforge.exe" "" "$INSTDIR\assets\branding\app-logo.ico"
  CreateShortCut "$DESKTOP\DownloadForge.lnk" "$INSTDIR\downloadforge.exe" "" "$INSTDIR\assets\branding\app-logo.ico"
  ; The browser extension: Chrome/Edge "Load unpacked" picks this folder (see INSTALL-EXTENSION.txt).
  CreateShortCut "$SMPROGRAMS\DownloadForge\Browser Extension.lnk" "$INSTDIR\extension"

  ; Register Windows Native Messaging for Chrome, Chromium, Brave, Edge, and Firefox in HKCU
  WriteRegStr HKCU "Software\Google\Chrome\NativeMessagingHosts\com.downloadforge.nativehost" "" "$INSTDIR\com.downloadforge.nativehost.json"
  WriteRegStr HKCU "Software\Chromium\NativeMessagingHosts\com.downloadforge.nativehost" "" "$INSTDIR\com.downloadforge.nativehost.json"
  WriteRegStr HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.downloadforge.nativehost" "" "$INSTDIR\com.downloadforge.nativehost.json"
  WriteRegStr HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.downloadforge.nativehost" "" "$INSTDIR\com.downloadforge.nativehost.json"
  WriteRegStr HKCU "Software\Mozilla\NativeMessagingHosts\com.downloadforge.nativehost" "" "$INSTDIR\com.downloadforge.nativehost.firefox.json"

  ; Generate Host Manifests with correct absolute path and allowed IDs from allowed_ids.nsh
  FileOpen $0 "$INSTDIR\com.downloadforge.nativehost.json" w
  FileWrite $0 '{"name":"com.downloadforge.nativehost","description":"DownloadForge Native Messaging Host","path":"$INSTDIR\\downloadforge-bridge.exe","type":"stdio","allowed_origins":[${ALLOWED_ORIGINS_JSON}]}'
  FileClose $0

  FileOpen $0 "$INSTDIR\com.downloadforge.nativehost.firefox.json" w
  FileWrite $0 '{"name":"com.downloadforge.nativehost","description":"DownloadForge Native Messaging Host","path":"$INSTDIR\\downloadforge-bridge.exe","type":"stdio","allowed_extensions":[${ALLOWED_EXTENSIONS_JSON}]}'
  FileClose $0

SectionEnd

Section -Post
  WriteUninstaller "$INSTDIR\uninst.exe"
  WriteRegStr HKCU "${PRODUCT_DIR_REGKEY}" "" "$INSTDIR\downloadforge.exe"
  WriteRegStr ${PRODUCT_UNINST_ROOT_KEY} "${PRODUCT_UNINST_KEY}" "DisplayName" "$(^Name)"
  WriteRegStr ${PRODUCT_UNINST_ROOT_KEY} "${PRODUCT_UNINST_KEY}" "UninstallString" "$INSTDIR\uninst.exe"
  WriteRegStr ${PRODUCT_UNINST_ROOT_KEY} "${PRODUCT_UNINST_KEY}" "DisplayIcon" "$INSTDIR\downloadforge.exe"
  WriteRegStr ${PRODUCT_UNINST_ROOT_KEY} "${PRODUCT_UNINST_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr ${PRODUCT_UNINST_ROOT_KEY} "${PRODUCT_UNINST_KEY}" "URLInfoAbout" "${PRODUCT_WEB_SITE}"
  WriteRegStr ${PRODUCT_UNINST_ROOT_KEY} "${PRODUCT_UNINST_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
SectionEnd

Function un.onUninstSuccess
  HideWindow
  MessageBox MB_ICONINFORMATION|MB_OK "$(^Name) was successfully removed from your computer."
FunctionEnd

!macro RemoveQtDirs
  RMDir /r "$INSTDIR\platforms"
  RMDir /r "$INSTDIR\styles"
  RMDir /r "$INSTDIR\imageformats"
  RMDir /r "$INSTDIR\iconengines"
  RMDir /r "$INSTDIR\generic"
  RMDir /r "$INSTDIR\networkinformation"
  RMDir /r "$INSTDIR\tls"
  RMDir /r "$INSTDIR\multimedia"
  RMDir /r "$INSTDIR\translations"
!macroend

Section Uninstall
  ; Remove Registry Keys
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.downloadforge.nativehost"
  DeleteRegKey HKCU "Software\Chromium\NativeMessagingHosts\com.downloadforge.nativehost"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.downloadforge.nativehost"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.downloadforge.nativehost"
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\com.downloadforge.nativehost"

  Delete "$SMPROGRAMS\DownloadForge\DownloadForge.lnk"
  Delete "$SMPROGRAMS\DownloadForge\Browser Extension.lnk"
  RMDir "$SMPROGRAMS\DownloadForge"
  Delete "$DESKTOP\DownloadForge.lnk"

  RMDir /r "$INSTDIR\assets"
  RMDir /r "$INSTDIR\extension"
  RMDir /r "$INSTDIR\licenses"
  ; Qt plugin folders written by windeployqt.
  !insertmacro RemoveQtDirs
  Delete "$INSTDIR\*.*"
  RMDir "$INSTDIR"

  DeleteRegKey ${PRODUCT_UNINST_ROOT_KEY} "${PRODUCT_UNINST_KEY}"
  DeleteRegKey HKCU "${PRODUCT_DIR_REGKEY}"
  SetAutoClose true
SectionEnd
