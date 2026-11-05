#ifndef IPCPROTOCOL_H
#define IPCPROTOCOL_H

#include <QByteArray>
#include <QJsonObject>
#include <QList>
#include <QString>

// Newline-delimited JSON framing between downloadforge-bridge and the desktop app.
// A message may arrive split across many socket reads; only complete lines are returned.
class IpcLineBuffer {
public:
    static constexpr qsizetype kMaxLineBytes = 4 * 1024 * 1024;

    // Appends bytes and returns every complete line. Returns false if a line exceeded the limit
    // (the connection should then be dropped).
    bool feed(const QByteArray& bytes, QList<QByteArray>& linesOut);

private:
    QByteArray m_pending;
};

// Per-launch shared secret: written to AppPaths::ipcInfoFile() with owner-only permissions and
// required in every message, so other local processes cannot inject downloads.
namespace IpcAuth {

QString generateToken();
// Constant-time comparison of the message token against the expected one.
bool tokenMatches(const QJsonObject& message, const QString& expected);
// Writes {"socket": ..., "token": ...} with permissions 0600. Returns false on failure.
bool writeInfoFile(const QString& path, const QString& socket, const QString& token);

} // namespace IpcAuth

#endif // IPCPROTOCOL_H
