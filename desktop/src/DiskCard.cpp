#include "DiskCard.h"
#include "AppPaths.h"
#include "AppTheme.h"

#include <QDir>
#include <QHBoxLayout>
#include <QLabel>
#include <QPainter>
#include <QPushButton>
#include <QStorageInfo>
#include <QVBoxLayout>

namespace {

// Half ring: `border` track, `primary` arc for the used share (the canvas gauge).
class Ring : public QWidget {
public:
    Ring(const double* used, QWidget* parent) : QWidget(parent), m_used(used)
    {
        setObjectName(QStringLiteral("diskRing"));
        setFixedSize(150, 80);
    }

protected:
    void paintEvent(QPaintEvent*) override
    {
        const ThemeTokens::Colours& c = currentThemeColours();
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        const QRectF arc(15, 18, 120, 120);
        QPen pen(QColor(c.border), 12, Qt::SolidLine, Qt::RoundCap);
        p.setPen(pen);
        p.drawArc(arc, 180 * 16, -180 * 16);
        pen.setColor(QColor(c.primary));
        p.setPen(pen);
        p.drawArc(arc, 180 * 16, int(-180 * 16 * qBound(0.0, *m_used, 1.0)));
    }

private:
    const double* m_used;
};

} // namespace

DiskCard::DiskCard(QWidget* parent) : QFrame(parent)
{
    setObjectName(QStringLiteral("diskCard"));
    setProperty("dfDiskCard", true);
    auto* col = new QVBoxLayout(this);
    col->setContentsMargins(14, 12, 14, 14);
    col->setSpacing(4);
    auto* title = new QLabel(tr("Disk space"), this);
    title->setStyleSheet(QStringLiteral("font-size: 13px; font-weight: 600;"));
    col->addWidget(title);
    m_ring = new Ring(&m_used, this);
    // The percent sits inside the ring, at its foot (board "Desktop").
    auto* ringCol = new QVBoxLayout(m_ring);
    ringCol->setContentsMargins(0, 0, 0, 0);
    ringCol->addStretch(1);
    m_percent = new QLabel(m_ring);
    m_percent->setObjectName(QStringLiteral("lblDiskPercent"));
    m_percent->setAlignment(Qt::AlignCenter);
    m_percent->setStyleSheet(QStringLiteral("font-size: 22px; font-weight: bold;"));
    ringCol->addWidget(m_percent);
    col->addWidget(m_ring, 0, Qt::AlignHCenter);
    m_path = new QLabel(this);
    m_path->setObjectName(QStringLiteral("lblDiskPath"));
    m_path->setProperty("dfMono", true);
    m_path->setAlignment(Qt::AlignCenter);
    setThemeRole(m_path, "muted");
    col->addWidget(m_path);
    auto* open = new QPushButton(tr("Open folder"), this);
    open->setObjectName(QStringLiteral("btnOpenFolder"));
    open->setProperty("dfPillButton", true);
    open->setToolTip(tr("Open the download folder to make room"));
    col->addSpacing(6);
    col->addWidget(open);
    connect(open, &QPushButton::clicked, this, &DiskCard::openFolderRequested);
    refresh();
}

void DiskCard::refresh()
{
    const QString dir = AppPaths::downloadsDir();
    QStorageInfo info(dir);
    if (!info.isValid()) info = QStorageInfo(QDir::homePath());
    const double total = double(info.bytesTotal());
    m_used = total > 0 ? (total - double(info.bytesAvailable())) / total : 0.0;
    m_percent->setText(QStringLiteral("%1%").arg(qRound(m_used * 100.0)));
    QString shown = QDir::toNativeSeparators(dir);
    const QString home = QDir::toNativeSeparators(QDir::homePath());
    if (shown.startsWith(home)) shown = QStringLiteral("~") + shown.mid(home.size());
    m_path->setText(m_path->fontMetrics().elidedText(shown, Qt::ElideMiddle, 190));
    m_path->setToolTip(QDir::toNativeSeparators(dir));
    setAccessibleName(tr("Disk space: %1 used").arg(m_percent->text()));
    m_ring->update();
}
