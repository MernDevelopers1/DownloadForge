#ifndef CATEGORIES_H
#define CATEGORIES_H

#include <QString>

// Maps a filename to its IDM-style category by extension:
// "Compressed", "Documents", "Music", "Programs", "Video" or "Other".
QString categoryForFilename(const QString& filename);

#endif // CATEGORIES_H
