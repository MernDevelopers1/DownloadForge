#ifndef LINKPICKERDIALOG_H
#define LINKPICKERDIALOG_H

#include <QDialog>
#include <QTableWidget>
#include <QLineEdit>
#include <QPushButton>
#include <QLabel>
#include <QCheckBox>
#include <QStringList>
#include <downloadforge.h>

struct PickedLink {
    QString url;
    QString filename;
    QString title;
    bool checked{true};
};

class LinkPickerDialog : public QDialog {
    Q_OBJECT

public:
    explicit LinkPickerDialog(df_engine_handle_t engineHandle = nullptr, QWidget *parent = nullptr);
    ~LinkPickerDialog() override = default;

    void setLinks(const QList<PickedLink>& links);
    QList<PickedLink> selectedLinks() const;

private slots:
    void applyFilter();
    void selectAll();
    void deselectAll();
    void invertSelection();

private:
    void setupUi();
    void updateCounts();

    df_engine_handle_t m_engineHandle{nullptr};
    QList<PickedLink> m_allLinks;

    // Board filter chips: "" (All), "Documents", "Compressed", "Media" (Video + Music), "Programs".
    QString m_kindFilter;
    QLabel *m_lblFound{nullptr};
    QLineEdit *m_editExtFilter{nullptr};
    QLineEdit *m_editRegexFilter{nullptr};
    QTableWidget *m_table{nullptr};
    QLabel *m_lblSummary{nullptr};
    QPushButton *m_btnSelectAll{nullptr};
    QPushButton *m_btnDeselectAll{nullptr};
    QPushButton *m_btnInvert{nullptr};
    QPushButton *m_btnDownload{nullptr};
    QPushButton *m_btnCancel{nullptr};
};

#endif // LINKPICKERDIALOG_H
