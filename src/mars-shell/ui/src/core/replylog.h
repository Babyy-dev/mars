#pragma once

#include <QObject>
#include <QString>
#include <QVariantMap>

class ReplyLog : public QObject
{
    Q_OBJECT
public:
    ReplyLog(const QString &what, QObject *parent) : QObject(parent), m_what(what) {}

    Q_INVOKABLE void report(bool ok, const QVariantMap &error) const;

private:
    QString m_what;
};
