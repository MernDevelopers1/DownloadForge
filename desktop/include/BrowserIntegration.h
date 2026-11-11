#ifndef BROWSER_INTEGRATION_H
#define BROWSER_INTEGRATION_H

#include <QString>

namespace BrowserIntegration {

// Canonical native messaging host name
inline const char* hostName() { return "com.downloadforge.nativehost"; }

// Resolves the bridge executable path (Windows: downloadforge-bridge.exe, Linux: downloadforge-bridge).
QString resolveBridgePath(const QString& customPath = QString());

// Verifies and repairs browser native messaging host manifests and registry keys (Windows) or config files (Linux).
bool repair(const QString& customBridgePath = QString());

// Returns true if native messaging hosts are currently registered.
bool isRegistered();

} // namespace BrowserIntegration

#endif // BROWSER_INTEGRATION_H

