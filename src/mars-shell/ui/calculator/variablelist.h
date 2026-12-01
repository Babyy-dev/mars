#pragma once

#include <QAbstractListModel>
#include <QList>
#include <QStringList>
#include <QtQml/qqmlregistration.h>

struct StoredVariable
{
    QString name;
    QString value;
    int rows = 0;
    int columns = 0;
    QStringList cells;

    friend bool operator==(const StoredVariable &, const StoredVariable &) = default;
};

class VariableList : public QAbstractListModel
{
    Q_OBJECT
    QML_ANONYMOUS
    Q_PROPERTY(QStringList names READ names NOTIFY namesChanged FINAL)
public:
    enum Roles { NameRole = Qt::UserRole + 1, ValueRole, RowsRole, ColumnsRole, CellsRole };
    using QAbstractListModel::QAbstractListModel;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    void replace(const QList<StoredVariable> &variables);
    QStringList names() const;

Q_SIGNALS:
    void namesChanged();

private:
    QList<StoredVariable> m_variables;
};
