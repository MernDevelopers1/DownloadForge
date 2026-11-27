#include "DashSelect.h"

#include <QXmlStreamReader>
#include <QXmlStreamWriter>
#include <QRegularExpression>

namespace {
int shortSideOf(const QXmlStreamAttributes& attrs)
{
    const int w = attrs.value(QStringLiteral("width")).toInt();
    const int h = attrs.value(QStringLiteral("height")).toInt();
    if (w > 0 && h > 0) return qMin(w, h);
    static const QRegularExpression label(QStringLiteral("^(\\d+)p?$"));
    const auto m = label.match(attrs.value(QStringLiteral("FBQualityLabel")).toString());
    if (m.hasMatch()) return m.captured(1).toInt();
    return h;
}

bool isVideo(const QXmlStreamAttributes& attrs)
{
    const QString mime = attrs.value(QStringLiteral("mimeType")).toString();
    const QString type = attrs.value(QStringLiteral("contentType")).toString();
    return mime.startsWith(QLatin1String("video")) || type == QLatin1String("video");
}
}

namespace {

/**
 * Copies one token with its names exactly as written. QXmlStreamWriter::writeCurrentToken applies
 * namespace processing, and Qt 6.4 (Ubuntu 24.04, the .deb's Qt) then rewrites the default DASH
 * namespace as an invented prefix: <n1:MPD xmlns:n1="urn:mpeg:..."> instead of <MPD xmlns=...>.
 * Writing the qualified names and the declarations as plain text keeps the manifest as it came.
 */
void copyToken(const QXmlStreamReader& reader, QXmlStreamWriter& writer)
{
    switch (reader.tokenType()) {
    case QXmlStreamReader::StartElement:
        writer.writeStartElement(reader.qualifiedName().toString());
        for (const QXmlStreamNamespaceDeclaration& ns : reader.namespaceDeclarations()) {
            const QString prefix = ns.prefix().toString();
            writer.writeAttribute(prefix.isEmpty() ? QStringLiteral("xmlns") : QStringLiteral("xmlns:") + prefix,
                                  ns.namespaceUri().toString());
        }
        for (const QXmlStreamAttribute& a : reader.attributes()) {
            writer.writeAttribute(a.qualifiedName().toString(), a.value().toString());
        }
        break;
    case QXmlStreamReader::EndElement:
        writer.writeEndElement();
        break;
    case QXmlStreamReader::Characters:
        if (reader.isCDATA()) writer.writeCDATA(reader.text().toString());
        else writer.writeCharacters(reader.text().toString());
        break;
    default:
        // The document start, comments, processing instructions, DTD: no element names involved.
        writer.writeCurrentToken(reader);
        break;
    }
}

} // namespace

QString DashSelect::keepShortSide(const QString& mpd, int shortSide)
{
    if (shortSide <= 0) return QString();
    QXmlStreamReader reader(mpd);
    QString out;
    QXmlStreamWriter writer(&out);
    bool inVideoSet = false;
    int kept = 0;
    while (!reader.atEnd()) {
        reader.readNext();
        if (reader.hasError()) return QString();
        if (reader.isStartElement() && reader.name() == QLatin1String("AdaptationSet")) {
            inVideoSet = isVideo(reader.attributes());
        } else if (reader.isEndElement() && reader.name() == QLatin1String("AdaptationSet")) {
            inVideoSet = false;
        } else if (reader.isStartElement() && reader.name() == QLatin1String("Representation")) {
            const QXmlStreamAttributes attrs = reader.attributes();
            if (inVideoSet || isVideo(attrs)) {
                if (shortSideOf(attrs) != shortSide) {
                    reader.skipCurrentElement(); // drop this Representation and its children
                    continue;
                }
                ++kept;
            }
        }
        copyToken(reader, writer);
    }
    if (reader.hasError() || kept == 0) return QString();
    return out;
}
