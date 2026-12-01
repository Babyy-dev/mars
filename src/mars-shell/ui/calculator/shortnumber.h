#pragma once

#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

QString scientificWithin(const QString &number, int roomInDigits);

class ShortNumber : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString number READ number WRITE setNumber NOTIFY numberChanged)
    Q_PROPERTY(int roomInDigits READ roomInDigits WRITE setRoomInDigits NOTIFY roomInDigitsChanged)
    Q_PROPERTY(QString scientific READ scientific NOTIFY scientificChanged)
public:
    using QObject::QObject;

    const QString &number() const { return m_number; }
    void setNumber(const QString &number);
    int roomInDigits() const { return m_roomInDigits; }
    void setRoomInDigits(int roomInDigits);
    const QString &scientific() const { return m_scientific; }

Q_SIGNALS:
    void numberChanged();
    void roomInDigitsChanged();
    void scientificChanged();

private:
    void rewrite();

    QString m_number;
    int m_roomInDigits = 0;
    QString m_scientific;
};
