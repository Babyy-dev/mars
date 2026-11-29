#pragma once

#include <QAbstractListModel>
#include <QList>
#include <QPointer>
#include <QtQml/qqmlregistration.h>

#include "client.h"

class RowLines : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(RowModel *rows READ rows WRITE setRows NOTIFY rowsChanged)
    Q_PROPERTY(int across READ across WRITE setAcross NOTIFY acrossChanged)
public:
    enum Roles { LineRowsRole = Qt::UserRole + 1, FirstRowRole };
    explicit RowLines(QObject *parent = nullptr) : QAbstractListModel(parent) {}

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    RowModel *rows() const { return m_rows.data(); }
    void setRows(RowModel *rows);
    int across() const { return m_across; }
    void setAcross(int across);

Q_SIGNALS:
    void rowsChanged();
    void acrossChanged();

private:
    void follow(RowModel *rows);
    void rowsShifted(int fromRow);
    void rowsEdited(const QModelIndex &first, const QModelIndex &last);
    void rowsMovedBetween(int start, int end, int destination);
    void relaid();
    int linesFor(int shownRows) const;
    int sourceCount() const;
    int lineOf(int row) const { return row / m_across; }

    QPointer<RowModel> m_rows;
    QList<QMetaObject::Connection> m_watches;
    int m_across = 1;
    int m_lineCount = 0;
};
