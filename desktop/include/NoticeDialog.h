#ifndef NOTICEDIALOG_H
#define NOTICEDIALOG_H

// Phase 13 (P13-3): the short message dialogs of the canvas (Download failed, File already exists,
// Refresh download address, Delete confirmation). A title, a muted message, optional extras (a mono
// detail card, a caps-labelled field, a note, a checkbox) and a footer of buttons. Colours come from
// the app style sheet; the glyph tile is painted from currentThemeColours().

#include <QDialog>

class QCheckBox;
class QHBoxLayout;
class QLabel;
class QLineEdit;
class QPushButton;
class QVBoxLayout;

class NoticeDialog : public QDialog {
    Q_OBJECT

public:
    enum class Glyph { None, Warning };
    enum class Role { Normal, Accent, Danger, DangerFilled };

    NoticeDialog(const QString& title, const QString& message, QWidget* parent = nullptr);

    void setGlyph(Glyph glyph);
    // A mono card under the message: `left` (may hold two lines) and an optional `right` value.
    void setDetail(const QString& left, const QString& right = QString());
    QLineEdit* addField(const QString& caption, const QString& value, const QString& objectName);
    QLabel* addNote(const QString& text, const char* tone);
    QCheckBox* addCheckBox(const QString& text, const QString& objectName);
    // Buttons are added left to right. Every button closes the dialog (accept); `clickedButton()`
    // tells which one. `stretch` makes the buttons share the footer width (File exists board).
    QPushButton* addButton(const QString& text, Role role, const QString& objectName, int stretch = 0);
    QPushButton* clickedButton() const { return m_clicked; }

    // Board "FileExists": 0 = cancel, 1 = overwrite, 2 = keep both (a numbered copy).
    static int askFileExists(QWidget* parent, const QString& name, const QString& dir, qint64 size);

private:
    QWidget* m_glyph{nullptr};
    QVBoxLayout* m_extras{nullptr};
    QHBoxLayout* m_buttons{nullptr};
    bool m_buttonsStarted{false};
    QPushButton* m_clicked{nullptr};
};

#endif // NOTICEDIALOG_H
