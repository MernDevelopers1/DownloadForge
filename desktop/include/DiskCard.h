#ifndef DISKCARD_H
#define DISKCARD_H

// Phase 13 (P13-2, board "Desktop"): the sidebar's disk card. A ring with the used share of the
// download folder's drive (QStorageInfo), the percent, the folder, and "Open folder".

#include <QFrame>

class QLabel;
class QPushButton;

class DiskCard : public QFrame {
    Q_OBJECT

public:
    explicit DiskCard(QWidget* parent = nullptr);
    // Re-reads the drive of the current download folder (AppPaths::downloadsDir()).
    void refresh();
    double usedFraction() const { return m_used; }

signals:
    void openFolderRequested();

private:
    QWidget* m_ring{nullptr};
    QLabel* m_percent{nullptr};
    QLabel* m_path{nullptr};
    double m_used{0.0};
};

#endif // DISKCARD_H
