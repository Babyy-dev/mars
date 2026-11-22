#pragma once

#include <QObject>
#include <QSocketNotifier>
#include <QtQml/qqmlregistration.h>

class QJSEngine;
class QQmlEngine;

class Clock : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(qint64 minute READ minute NOTIFY minuteChanged)
    Q_PROPERTY(qint64 day READ day NOTIFY dayChanged)
public:
    static Clock *create(QQmlEngine *, QJSEngine *);
    qint64 minute() const { return m_minute; }
    qint64 day() const { return m_day; }
    Q_INVOKABLE QString format(const QString &fmt, qint64 minute = 0) const;
    Q_INVOKABLE double monotonic() const;

Q_SIGNALS:
    void minuteChanged();
    void dayChanged();

private:
    explicit Clock(QObject *parent = nullptr);
    void armAtNextMinute();
    void fired();
    static qint64 localDay();

    int m_fd = -1;
    QSocketNotifier *m_notifier = nullptr;
    qint64 m_minute = 0;
    qint64 m_day = 0;
};
