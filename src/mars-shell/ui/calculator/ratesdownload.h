#pragma once

#include <QHash>
#include <QList>
#include <QNetworkAccessManager>
#include <QObject>

#include "ratesfile.h"

class QNetworkReply;

class RatesDownload : public QObject
{
    Q_OBJECT
public:
    explicit RatesDownload(QList<RatesFile> files);

    void start();

Q_SIGNALS:
    void finished(bool saved);

private:
    struct Attempt
    {
        qsizetype file = 0;
        qsizetype site = 0;
    };

    void ask(Attempt attempt);
    void receive(QNetworkReply *reply);
    bool written(QNetworkReply *reply, Attempt attempt) const;

    const QList<RatesFile> m_files;
    QNetworkAccessManager m_network;
    QHash<QNetworkReply *, Attempt> m_attempts;
    bool m_saved = false;
};
