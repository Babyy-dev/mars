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
public:
    static Clock *create(QQmlEngine *, QJSEngine *);
    qint64 minute() const { return m_minute; }
    Q_INVOKABLE QString format(const QString &fmt, qint64 minute = 0) const;
    Q_INVOKABLE double monotonic() const;

Q_SIGNALS:
    void minuteChanged();

private:
    explicit Clock(QObject *parent = nullptr);
    void armAtNextMinute();
    void fired();

    int m_fd = -1;
    QSocketNotifier *m_notifier = nullptr;
    qint64 m_minute = 0;
};
