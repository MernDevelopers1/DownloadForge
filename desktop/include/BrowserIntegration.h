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

} // namespace BrowserIntegration

#endif // BROWSER_INTEGRATION_H

