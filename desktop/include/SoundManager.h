#ifndef SOUNDMANAGER_H
#define SOUNDMANAGER_H

#include <QObject>
#include <QString>
#include <downloadforge.h>

class SoundManager : public QObject {
    Q_OBJECT

public:
    enum SoundEvent {
        Complete,
        Error,
        QueueFinished
    };

    static SoundManager& instance();

    void setEngineHandle(df_engine_handle_t engine) { m_engineHandle = engine; }
    void playEventSound(SoundEvent event);
    void playCustomSound(const QString& filePath);

    bool isEnabled() const;
    void setEnabled(bool enabled);

private:
    explicit SoundManager(QObject *parent = nullptr);
    ~SoundManager() override = default;

    void playWav(const QString& soundPath);

    df_engine_handle_t m_engineHandle{nullptr};
    bool m_fallbackEnabled{true};
};

#endif // SOUNDMANAGER_H

