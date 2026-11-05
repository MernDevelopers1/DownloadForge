#ifndef AUTOSTART_H
#define AUTOSTART_H

#include <QString>

// "Launch DownloadForge on system startup" (setting general.start_on_login).
//   Linux:   <XDG config>/autostart/downloadforge.desktop (XDG Autostart spec)
//   Windows: HKCU\Software\Microsoft\Windows\CurrentVersion\Run\DownloadForge
// Other platforms: not supported yet (apply() returns false).
namespace Autostart {

// Location of the Linux autostart entry (empty on other platforms).
QString entryPath();
// Creates or removes the login entry for `executable`. Returns true on success.
bool apply(bool enabled, const QString& executable);
bool isEnabled();
// Quotes one Exec argument per the Desktop Entry spec (paths may contain spaces).
QString quoteExecArg(const QString& arg);

} // namespace Autostart

#endif // AUTOSTART_H
