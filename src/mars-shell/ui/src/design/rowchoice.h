#pragma once

#include <QHash>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QStringList>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

#include "client.h"

class RowChoice : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(RowModel *rows READ rows WRITE setRows NOTIFY rowsChanged)
    Q_PROPERTY(int count READ count WRITE setCount NOTIFY countChanged)
    Q_PROPERTY(bool multiple READ multiple WRITE setMultiple NOTIFY multipleChanged)
    Q_PROPERTY(bool keyedByPath READ keyedByPath WRITE setKeyedByPath NOTIFY keyedByPathChanged)
    Q_PROPERTY(int typeAheadMs READ typeAheadMs WRITE setTypeAheadMs NOTIFY typeAheadMsChanged)
    Q_PROPERTY(QStringList chosen READ chosen WRITE setChosen NOTIFY chosenChanged)
    Q_PROPERTY(QVariantList chosenRows READ chosenRows NOTIFY chosenRowsChanged)
    Q_PROPERTY(int cursor READ cursor WRITE setCursor NOTIFY cursorChanged)
public:
    explicit RowChoice(QObject *parent = nullptr);

    RowModel *rows() const { return m_rows.data(); }
    void setRows(RowModel *rows);
    int count() const { return m_count; }
    void setCount(int count);
    bool multiple() const { return m_multiple; }
    void setMultiple(bool multiple);
    bool keyedByPath() const { return m_keyedByPath; }
    void setKeyedByPath(bool byPath);
    int typeAheadMs() const { return m_typed.interval(); }
    void setTypeAheadMs(int ms);
    QStringList chosen() const { return m_chosen; }
    void setChosen(const QStringList &chosen);
    QVariantList chosenRows() const { return m_chosenRows; }
    int cursor() const { return m_cursor; }
    void setCursor(int cursor);

    Q_INVOKABLE QString idOf(const QString &path) const;
    Q_INVOKABLE bool has(const QString &path) const { return m_chosenSet.contains(path); }
    Q_INVOKABLE void choose(int index, int modifiers);
    Q_INVOKABLE void toggle(int index);
    Q_INVOKABLE int step(int by, int modifiers);
    Q_INVOKABLE int typeAhead(const QString &letter);
    Q_INVOKABLE void chooseAll();
    Q_INVOKABLE void chooseRow(const QVariantMap &row);
    Q_INVOKABLE void clear();

Q_SIGNALS:
    void rowsChanged();
    void countChanged();
    void multipleChanged();
    void keyedByPathChanged();
    void typeAheadMsChanged();
    void chosenChanged();
    void chosenRowsChanged();
    void cursorChanged();

private:
    QVariantMap rowAt(int index) const;
    QString pathAt(int index) const;
    QStringList range(int from, int to) const;
    QStringList flipped(const QString &path) const;
    void refreshRows();

    QPointer<RowModel> m_rows;
    QList<QMetaObject::Connection> m_watches;
    int m_count = 0;
    bool m_multiple = false;
    bool m_keyedByPath = false;
    QStringList m_chosen;
    QSet<QString> m_chosenSet;
    QHash<QString, QVariantMap> m_outside;
    QVariantList m_chosenRows;
    int m_cursor = -1;
    int m_anchor = -1;
    QString m_typedText;
    QTimer m_typed;
};
