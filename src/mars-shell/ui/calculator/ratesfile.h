#pragma once

#include <QByteArrayList>
#include <QList>
#include <QString>
#include <QUrl>

struct RatesSite
{
    QUrl url;
    QList<QByteArrayList> marks;
};

struct RatesFile
{
    QString path;
    QList<RatesSite> sites;
    bool datedByServer = false;
};
