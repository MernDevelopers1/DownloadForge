#include "SoundManager.h"
#include "AppPaths.h"
#include <QFile>
#include <QFileInfo>
#include <cstring>

#if defined(HAVE_QT_MULTIMEDIA)
#include <QAudioDevice>
#include <QMediaDevices>
#include <QSoundEffect>
#include <QUrl>
#endif

#if defined(Q_OS_WIN)
#include <windows.h>
#include <mmsystem.h>
#endif

SoundManager& SoundManager::instance()
{
    static SoundManager mgr;
    return mgr;
}

SoundManager::SoundManager(QObject *parent)
    : QObject(parent)
{
}

bool SoundManager::isEnabled() const
{
    if (m_engineHandle) {
        char buf[32] = {0};
        if (df_setting_get(m_engineHandle, "sounds.enabled", buf, sizeof(buf)) == DF_OK) {
            return std::strcmp(buf, "false") != 0;
        }
    }
    return m_fallbackEnabled;
}

void SoundManager::setEnabled(bool enabled)
{
    m_fallbackEnabled = enabled;
    if (m_engineHandle) {
        df_setting_set(m_engineHandle, "sounds.enabled", enabled ? "true" : "false");
    }
}

void SoundManager::playEventSound(SoundEvent event)
{
    if (!isEnabled()) return;

    QString soundKey;
    QString defaultAsset;

    switch (event) {
        case Complete:
            soundKey = "sounds.complete";
            defaultAsset = "sounds/download-complete.wav";
            break;
        case Error:
            soundKey = "sounds.error";
            defaultAsset = "sounds/download-error.wav";
            break;
        case QueueFinished:
            soundKey = "sounds.queue_finished";
            defaultAsset = "sounds/queue-finished.wav";
            break;
    }

    QString soundPath;
    if (m_engineHandle && !soundKey.isEmpty()) {
        char buf[1024] = {0};
        if (df_setting_get(m_engineHandle, soundKey.toUtf8().constData(), buf, sizeof(buf)) == DF_OK && std::strlen(buf) > 0) {
            soundPath = QString::fromUtf8(buf);
        }
    }

    if (soundPath.isEmpty() || !QFile::exists(soundPath)) {
        soundPath = AppPaths::assetFile(defaultAsset);
    }

    if (!soundPath.isEmpty() && QFile::exists(soundPath)) {
        playWav(soundPath);
    }
}

void SoundManager::playCustomSound(const QString& filePath)
{
    if (!isEnabled() || filePath.isEmpty() || !QFile::exists(filePath)) return;
    playWav(filePath);
}

void SoundManager::playWav(const QString& soundPath)
{
#if defined(HAVE_QT_MULTIMEDIA)
    // Headless sessions can report completion or errors without any output device.
    if (QMediaDevices::defaultAudioOutput().isNull()) return;
    auto *effect = new QSoundEffect(this);
    effect->setSource(QUrl::fromLocalFile(soundPath));
    connect(effect, &QSoundEffect::playingChanged, [effect]() {
        if (!effect->isPlaying()) {
            effect->deleteLater();
        }
    });
    effect->play();
#elif defined(Q_OS_WIN)
    PlaySoundW(reinterpret_cast<LPCWSTR>(soundPath.utf16()), NULL, SND_FILENAME | SND_ASYNC | SND_NODEFAULT);
#else
    // Pure in-process audio handling without paplay / powershell subprocesses.
    // QSoundEffect is active when Qt6::Multimedia is present.
#endif
}

