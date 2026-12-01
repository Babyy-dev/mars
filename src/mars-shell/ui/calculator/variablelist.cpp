#include "variablelist.h"

int VariableList::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_variables.size());
}

QVariant VariableList::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const StoredVariable &variable = m_variables.at(index.row());
    switch (role) {
    case NameRole:
        return variable.name;
    case ValueRole:
        return variable.value;
    case RowsRole:
        return variable.rows;
    case ColumnsRole:
        return variable.columns;
    case CellsRole:
        return variable.cells;
    }
    return {};
}

QHash<int, QByteArray> VariableList::roleNames() const
{
    return {{NameRole, "name"},
            {ValueRole, "value"},
            {RowsRole, "rows"},
            {ColumnsRole, "columns"},
            {CellsRole, "cells"}};
}

void VariableList::replace(const QList<StoredVariable> &variables)
{
    if (variables == m_variables)
        return;
    const QStringList namesBefore = names();
    beginResetModel();
    m_variables = variables;
    endResetModel();
    if (names() != namesBefore)
        Q_EMIT namesChanged();
}

QStringList VariableList::names() const
{
    QStringList listed;
    for (const StoredVariable &variable : m_variables)
        listed << variable.name;
    return listed;
}
