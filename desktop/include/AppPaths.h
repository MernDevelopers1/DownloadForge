#ifndef APPPATHS_H
#define APPPATHS_H

#include <QString>

// Single source of truth for every filesystem location the desktop app uses.
// Nothing in the app may hard-code a path; per-user locations come from QStandardPaths.
//
//   dataDir()      Linux: ~/.local/share/DownloadForge      Windows: %LOCALAPPDATA%\DownloadForge
//   partsDir()     <dataDir>/parts   (engine .part files and downloads.db)
//   downloadsDir() setDownloadsDir() value (from setting downloads.default_directory), default: the OS Downloads folder
//   ipcSocket()    Linux: $XDG_RUNTIME_DIR/downloadforge/ipc.sock   Windows: named pipe downloadforge-<user>
//   ipcInfoFile()  <dataDir>/ipc.json  (socket + token, read by downloadforge-bridge; mode 0600)
namespace AppPaths {

QString dataDir();
QString partsDir();
QString downloadsDir();
void setDownloadsDir(const QString& dir);
QString ipcSocket();
QString ipcInfoFile();

// Locates a bundled asset on disk (build tree or installed layout); empty if not found.
QString assetFile(const QString& relativePath);

} // namespace AppPaths

#endif // APPPATHS_H
