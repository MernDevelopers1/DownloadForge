#ifndef DASHSELECT_H
#define DASHSELECT_H

#include <QString>

namespace DashSelect {
// Returns the manifest with only the video Representations whose short side (min of width and
// height, else FBQualityLabel) is `shortSide`; audio and everything else are kept. Returns an
// empty string when no video Representation matches or the XML is invalid: the caller reports an
// error instead of downloading a quality the user did not choose.
QString keepShortSide(const QString& mpd, int shortSide);
}

#endif // DASHSELECT_H
