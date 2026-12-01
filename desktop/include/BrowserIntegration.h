#ifndef BROWSER_INTEGRATION_H
#define BROWSER_INTEGRATION_H

#include <QString>
#include <QStringList>

namespace BrowserIntegration {

// Canonical native messaging host name
inline const char* hostName() { return "com.downloadforge.nativehost"; }

// Canonical allowed extension IDs read from extension/allowed-ids.json
QStringList allowedChromiumIds();
QStringList allowedFirefoxIds();

// Resolves the bridge executable path (Windows: downloadforge-bridge.exe, Linux: downloadforge-bridge).
QString resolveBridgePath(const QString& customPath = QString());

// Verifies and repairs browser native messaging host manifests and registry keys (Windows) or config files (Linux).
bool repair(const QString& customBridgePath = QString());

// Returns true if native messaging hosts are currently registered.
bool isRegistered();

// The ID Chrome gives the unpacked extension (from the manifest "key"; allowed by the host).
inline const char* unpackedChromeId() { return "dbnjkkbpijeedjeobakkomeninodanfi"; }

// The folder holding the unpacked extension builds (chrome/ and firefox/) shipped with the app
// in `appDir`: <appDir>/extension (Windows installer), <appDir>/../share/downloadforge/extension
// (.deb, AppImage), <appDir>/../../extension/dist (a development build in desktop/build).
// Empty when none has chrome/manifest.json.
QString findExtensionDir(const QString& appDir);

// The folder the user loads in the browser. Usually findExtensionDir(); when that folder does
// not stay put (an AppImage is mounted at a new path on every start) it is copied to
// <data>/browser-extension first, and the copy is refreshed when the shipped one changes.
// Empty when the app ships no extension.
QString extensionDir();

// Copies `bundled` to `stable` unless `stable` already holds identical files. Returns `stable`,
// or an empty string when the copy failed.
QString syncExtensionCopy(const QString& bundled, const QString& stable);

} // namespace BrowserIntegration

#endif // BROWSER_INTEGRATION_H

