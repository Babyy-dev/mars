#include "browselist.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

const QString kNameSeparator = u" · "_s;

}

void BrowseList::setVocabulary(Vocabulary *vocabulary)
{
    if (vocabulary == m_vocabulary)
        return;
    if (m_vocabulary)
        disconnect(m_vocabulary, nullptr, this, nullptr);
    m_vocabulary = vocabulary;
    if (m_vocabulary)
        connect(m_vocabulary, &Vocabulary::wordsChanged, this, &BrowseList::list);
    Q_EMIT vocabularyChanged();
    list();
}

void BrowseList::setKind(Words::Kind kind)
{
    if (kind == m_kind)
        return;
    m_kind = kind;
    Q_EMIT kindChanged();
    list();
}

void BrowseList::setFilter(const QString &filter)
{
    if (filter == m_filter)
        return;
    m_filter = filter;
    Q_EMIT filterChanged();
    list();
}

int BrowseList::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant BrowseList::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const Word &word = wordAt(index.row());
    switch (role) {
    case TitleRole:
        return word.title;
    case NamesRole:
        return word.names.join(kNameSeparator);
    case GroupRole:
        return groupName(word);
    case StartsGroupRole:
        return index.row() == 0 || wordAt(index.row() - 1).category != word.category;
    case InsertionRole:
        return word.insertion(word.names.constFirst());
    }
    return {};
}

QHash<int, QByteArray> BrowseList::roleNames() const
{
    return {{TitleRole, "title"},
            {NamesRole, "names"},
            {GroupRole, "group"},
            {StartsGroupRole, "startsGroup"},
            {InsertionRole, "insertion"}};
}

bool BrowseList::shown(const Word &word) const
{
    if (word.kind != m_kind)
        return false;
    const QString filter = m_filter.trimmed();
    if (filter.isEmpty())
        return true;
    const auto matches = [&](const QString &text) {
        return text.contains(filter, Qt::CaseInsensitive);
    };
    return matches(word.title) || std::ranges::any_of(word.names, matches);
}

void BrowseList::list()
{
    QList<qsizetype> rows;
    const QList<Word> words = m_vocabulary ? m_vocabulary->words() : QList<Word>();
    for (qsizetype word = 0; word < words.size(); ++word) {
        if (shown(words.at(word)))
            rows.append(word);
    }
    std::ranges::sort(rows, [&](qsizetype left, qsizetype right) {
        const Word &first = words.at(left);
        const Word &second = words.at(right);
        if (first.category != second.category)
            return first.category.localeAwareCompare(second.category) < 0;
        return first.title.localeAwareCompare(second.title) < 0;
    });
    const bool countChanges = rows.size() != m_rows.size();
    beginResetModel();
    m_rows = rows;
    endResetModel();
    if (countChanges)
        Q_EMIT countChanged();
}

const Word &BrowseList::wordAt(int row) const
{
    return m_vocabulary->words().at(m_rows.at(row));
}
