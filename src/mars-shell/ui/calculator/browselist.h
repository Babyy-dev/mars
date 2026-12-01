#pragma once

#include <QAbstractListModel>
#include <QList>
#include <QPointer>
#include <QString>
#include <QtQml/qqmlregistration.h>

#include "vocabulary.h"
#include "words.h"

class BrowseList : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(Vocabulary *vocabulary READ vocabulary WRITE setVocabulary NOTIFY vocabularyChanged
                   FINAL)
    Q_PROPERTY(Words::Kind kind READ kind WRITE setKind NOTIFY kindChanged FINAL)
    Q_PROPERTY(QString filter READ filter WRITE setFilter NOTIFY filterChanged FINAL)
    Q_PROPERTY(int count READ rowCount NOTIFY countChanged FINAL)
public:
    enum Roles {
        TitleRole = Qt::UserRole + 1,
        NamesRole,
        GroupRole,
        StartsGroupRole,
        InsertionRole
    };

    using QAbstractListModel::QAbstractListModel;

    Vocabulary *vocabulary() const { return m_vocabulary; }
    void setVocabulary(Vocabulary *vocabulary);
    Words::Kind kind() const { return m_kind; }
    void setKind(Words::Kind kind);
    const QString &filter() const { return m_filter; }
    void setFilter(const QString &filter);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

Q_SIGNALS:
    void vocabularyChanged();
    void kindChanged();
    void filterChanged();
    void countChanged();

private:
    bool shown(const Word &word) const;
    void list();
    const Word &wordAt(int row) const;

    QPointer<Vocabulary> m_vocabulary;
    Words::Kind m_kind = Words::Kind::Unit;
    QString m_filter;
    QList<qsizetype> m_rows;
};
