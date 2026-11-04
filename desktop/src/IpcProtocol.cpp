#include "IpcProtocol.h"

#include <QFile>
#include <QJsonDocument>
#include <QRandomGenerator>
#include <QSaveFile>

bool IpcLineBuffer::feed(const QByteArray& bytes, QList<QByteArray>& linesOut)
{
    m_pending.append(bytes);
    qsizetype newline;
    while ((newline = m_pending.indexOf('\n')) >= 0) {
        QByteArray line = m_pending.left(newline).trimmed();
        m_pending.remove(0, newline + 1);
        if (line.size() > kMaxLineBytes) return false;
        if (!line.isEmpty()) linesOut.append(line);
    }
    if (m_pending.size() > kMaxLineBytes) {
        m_pending.clear();
        return false;
    }
    return true;
}

namespace IpcAuth {

QString generateToken()
{
    QByteArray raw(32, Qt::Uninitialized);
    auto *gen = QRandomGenerator::system();
    for (int i = 0; i < raw.size(); ++i) {
        raw[i] = static_cast<char>(gen->bounded(256));
    }
    return QString::fromLatin1(raw.toHex());
}

bool tokenMatches(const QJsonObject& message, const QString& expected)
{
    const QByteArray given = message.value("token").toString().toLatin1();
    const QByteArray want = expected.toLatin1();
    if (want.isEmpty() || given.size() != want.size()) return false;
    unsigned char diff = 0;
    for (qsizetype i = 0; i < want.size(); ++i) {
        diff |= static_cast<unsigned char>(given[i] ^ want[i]);
    }
    return diff == 0;
}

bool writeInfoFile(const QString& path, const QString& socket, const QString& token)
{
    QSaveFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) return false;
    // Restrict before any secret is written.
    file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner);
    QJsonObject info{{"socket", socket}, {"token", token}, {"version", 1}};
    file.write(QJsonDocument(info).toJson(QJsonDocument::Compact));
    if (!file.commit()) return false;
    return QFile::setPermissions(path, QFileDevice::ReadOwner | QFileDevice::WriteOwner);
}

} // namespace IpcAuth
