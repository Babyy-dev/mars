#pragma once

#include <QString>
#include <QVariantMap>
#include <functional>
#include <memory>

class CopyLink;

struct KeptFiles
{
    QVariantMap types;
    QString imagePath;
    QString mark;
};

class KeptClipboard
{
public:
    KeptClipboard(KeptFiles files, std::function<void()> onEnded);
    ~KeptClipboard();

    KeptClipboard(const KeptClipboard &) = delete;
    KeptClipboard &operator=(const KeptClipboard &) = delete;

    static void settleBeforeQuit();

private:
    std::shared_ptr<CopyLink> m_link;
};
