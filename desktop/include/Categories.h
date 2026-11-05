#ifndef CATEGORIES_H
#define CATEGORIES_H

#include <QString>
#include <QStringList>
#include <vector>

struct CustomCategory {
    QString name;
    QStringList extensions;
    QString folder;

    bool operator==(const CustomCategory& other) const {
        return name == other.name && extensions == other.extensions && folder == other.folder;
    }
};

class CategoryManager {
public:
    static CategoryManager& instance();

    void loadFromJson(const QString& jsonStr);
    QString saveToJson() const;

    const std::vector<CustomCategory>& customCategories() const { return m_customCategories; }
    void addCategory(const CustomCategory& cat);
    bool updateCategory(int index, const CustomCategory& cat);
    bool removeCategory(int index);
    bool removeCategoryByName(const QString& name);
    void clear();

    QString categoryForFilename(const QString& filename) const;
    QString defaultFolderForCategory(const QString& category) const;

private:
    CategoryManager() = default;
    std::vector<CustomCategory> m_customCategories;
};

// Maps a filename to its IDM-style category:
// Checks custom categories first, then built-in ("Compressed", "Documents", "Music", "Programs", "Video" or "Other").
QString categoryForFilename(const QString& filename);

#endif // CATEGORIES_H
