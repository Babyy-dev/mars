#pragma once

#include <QFont>
#include <QObject>
#include <QtQml/qqmlregistration.h>

#include "client.h"
#include "columnmath.h"

class ColumnFit : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(double least MEMBER m_least)
    Q_PROPERTY(double most MEMBER m_most)
    Q_PROPERTY(double rowRoom MEMBER m_rowRoom)
    Q_PROPERTY(QFont font MEMBER m_font)
public:
    explicit ColumnFit(QObject *parent = nullptr) : QObject(parent) {}

    Q_INVOKABLE double fit(RowModel *rows) const;
    Q_INVOKABLE double clamped(double wanted) const;

private:
    columns::Limits limits() const { return {m_least, m_most, m_rowRoom}; }

    double m_least = 0, m_most = 0, m_rowRoom = 0;
    QFont m_font;
};
