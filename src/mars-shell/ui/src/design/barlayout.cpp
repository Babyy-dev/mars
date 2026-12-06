#include "barlayout.h"

#include <QtQml/qqml.h>
#include <QtQuick/private/qquickitem_p.h>
#include <algorithm>
#include <cmath>
#include <utility>

#include "concentric.h"
#include "spring.h"

using namespace Qt::StringLiterals;

namespace {

constexpr QQuickItemPrivate::ChangeTypes kWatched =
    QQuickItemPrivate::Geometry | QQuickItemPrivate::Visibility;

constexpr std::array kPlaceNames{"left"_L1, "middle"_L1, "right"_L1};
constexpr int kBoxRole = Qt::UserRole;

QStringList flat(const QList<QStringList> &groups)
{
    QStringList keys;
    for (const QStringList &group : groups)
        keys += group;
    return keys;
}

}

BarLayoutAttached::BarLayoutAttached(QObject *owner) : QObject(owner) {}

BarLayout *BarLayoutAttached::layout() const
{
    const auto *item = qobject_cast<QQuickItem *>(parent());
    return item ? qobject_cast<BarLayout *>(item->parentItem()) : nullptr;
}

void BarLayoutAttached::setExtraBefore(qreal extraBefore)
{
    if (m_extraBefore == extraBefore)
        return;
    m_extraBefore = extraBefore;
    if (BarLayout *around = layout())
        around->polish();
    Q_EMIT extraBeforeChanged();
}

void BarLayoutAttached::setFill(const QRectF &fill)
{
    if (m_fill == fill)
        return;
    m_fill = fill;
    if (BarLayout *around = layout(); around && around->drawn())
        around->polish();
    Q_EMIT fillChanged();
}

int BarIslands::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : static_cast<int>(m_boxes.size());
}

QVariant BarIslands::data(const QModelIndex &index, int role) const
{
    if (role != kBoxRole || index.row() < 0 || index.row() >= rowCount())
        return {};
    return m_boxes[static_cast<std::size_t>(index.row())];
}

QHash<int, QByteArray> BarIslands::roleNames() const
{
    return {{kBoxRole, "box"}};
}

void BarIslands::show(const std::vector<QRectF> &boxes)
{
    const int before = rowCount();
    const int now = static_cast<int>(boxes.size());
    if (now < before) {
        beginRemoveRows({}, now, before - 1);
        m_boxes.resize(boxes.size());
        endRemoveRows();
    }
    for (int row = 0; row < std::min(before, now); ++row) {
        const auto at = static_cast<std::size_t>(row);
        if (m_boxes[at] == boxes[at])
            continue;
        m_boxes[at] = boxes[at];
        Q_EMIT dataChanged(index(row), index(row), {kBoxRole});
    }
    if (now > before) {
        beginInsertRows({}, before, now - 1);
        m_boxes.insert(m_boxes.end(), boxes.begin() + before, boxes.end());
        endInsertRows();
    }
}

BarLayout::BarLayout(QQuickItem *parent) : QQuickItem(parent) {}

BarLayout::~BarLayout()
{
    for (const auto &[key, piece] : m_pieces)
        QQuickItemPrivate::get(piece.item)->removeItemChangeListener(this, kWatched);
}

BarLayoutAttached *BarLayout::qmlAttachedProperties(QObject *owner)
{
    return new BarLayoutAttached(owner);
}

QVariantMap BarLayout::places() const
{
    QVariantMap stated;
    for (std::size_t place = 0; place < PlaceCount; ++place) {
        QVariantList groups;
        for (const Group &group : m_places[place])
            groups.push_back(group);
        stated.insert(kPlaceNames[place], groups);
    }
    return stated;
}

void BarLayout::setPlaces(const QVariantMap &places)
{
    Groups stated;
    for (std::size_t place = 0; place < PlaceCount; ++place) {
        const QVariantList groups = places.value(kPlaceNames[place]).toList();
        for (const QVariant &group : groups)
            stated[place].push_back(group.toStringList());
    }
    if (stated == m_places)
        return;
    const bool endsMoved = flat(stated[Right]) != ends();
    m_places = std::move(stated);
    m_rearranged = true;
    polish();
    if (endsMoved)
        Q_EMIT endsChanged();
    Q_EMIT placesChanged();
}

QStringList BarLayout::keys() const
{
    QStringList keys;
    for (const QList<Group> &groups : m_places)
        keys += flat(groups);
    return keys;
}

QStringList BarLayout::ends() const
{
    return flat(m_places[Right]);
}

void BarLayout::setSpacing(qreal spacing)
{
    if (m_spacing == spacing)
        return;
    m_spacing = spacing;
    polish();
    Q_EMIT spacingChanged();
}

void BarLayout::setSide(qreal side)
{
    if (m_side == side)
        return;
    m_side = side;
    polish();
    Q_EMIT sideChanged();
}

void BarLayout::setDrawn(bool drawn)
{
    if (m_drawn == drawn)
        return;
    m_drawn = drawn;
    polish();
    Q_EMIT drawnChanged();
}

void BarLayout::setIslandHeight(qreal islandHeight)
{
    if (m_islandHeight == islandHeight)
        return;
    m_islandHeight = islandHeight;
    polish();
    Q_EMIT islandHeightChanged();
}

void BarLayout::setFillHeight(qreal fillHeight)
{
    if (m_fillHeight == fillHeight)
        return;
    m_fillHeight = fillHeight;
    polish();
    Q_EMIT fillHeightChanged();
}

void BarLayout::setFeel(QPointF feel)
{
    if (m_feel == feel)
        return;
    m_feel = feel;
    Q_EMIT feelChanged();
}

void BarLayout::setLandFeel(QPointF landFeel)
{
    if (m_landFeel == landFeel)
        return;
    m_landFeel = landFeel;
    Q_EMIT landFeelChanged();
}

QVariantMap BarLayout::items() const
{
    QVariantMap items;
    for (const auto &[key, piece] : m_pieces)
        items.insert(key, QVariant::fromValue(piece.item));
    return items;
}

QVariantMap BarLayout::slotsByKey() const
{
    QVariantMap slots;
    for (const auto &[key, piece] : m_pieces)
        if (piece.placed)
            slots.insert(key, piece.box);
    return slots;
}

void BarLayout::adopt(const QString &key, QQuickItem *item)
{
    if (const Piece *known = pieceOf(key))
        forget(known->item);
    Piece piece;
    piece.key = key;
    piece.item = item;
    piece.stated =
        qobject_cast<BarLayoutAttached *>(qmlAttachedPropertiesObject<BarLayout>(item));
    QQuickItemPrivate::get(item)->addItemChangeListener(this, kWatched);
    m_pieces.insert_or_assign(key, std::move(piece));
    polish();
    Q_EMIT itemsChanged();
}

void BarLayout::hold(const QString &key, qreal x)
{
    Piece *piece = pieceOf(key);
    if (!piece)
        return;
    piece->held = true;
    piece->landing = false;
    piece->heldX = x;
    if (piece->glide)
        piece->glide->jump(0);
    show(*piece);
}

void BarLayout::letGo(const QString &key, qreal speed)
{
    Piece *piece = pieceOf(key);
    if (!piece || !piece->held)
        return;
    piece->held = false;
    const qreal offset = piece->heldX - piece->box.x();
    if (offset == 0 && speed == 0) {
        Q_EMIT settled(key);
        return;
    }
    piece->landing = true;
    glideFrom(*piece, offset, m_landFeel);
    piece->glide->setSpeed(speed);
}

void BarLayout::componentComplete()
{
    QQuickItem::componentComplete();
    polish();
}

void BarLayout::itemChange(ItemChange change, const ItemChangeData &data)
{
    if (change == ItemChildRemovedChange)
        forget(data.item);
    QQuickItem::itemChange(change, data);
}

void BarLayout::geometryChange(const QRectF &now, const QRectF &before)
{
    QQuickItem::geometryChange(now, before);
    if (now.size() != before.size())
        polish();
}

void BarLayout::itemGeometryChanged(QQuickItem *, QQuickGeometryChange change, const QRectF &)
{
    if (change.sizeChange())
        polish();
}

void BarLayout::itemVisibilityChanged(QQuickItem *)
{
    polish();
}

bool BarLayout::isLaidOut(const QQuickItem *child)
{
    return QQuickItemPrivate::get(child)->explicitVisible && child->width() > 0 &&
           child->height() > 0;
}

BarLayout::Piece *BarLayout::pieceOf(const QString &key)
{
    const auto found = m_pieces.find(key);
    return found == m_pieces.end() ? nullptr : &found->second;
}

void BarLayout::forget(const QQuickItem *item)
{
    const auto found = std::ranges::find_if(
        m_pieces, [item](const auto &each) { return each.second.item == item; });
    if (found == m_pieces.end())
        return;
    QQuickItemPrivate::get(found->second.item)->removeItemChangeListener(this, kWatched);
    m_pieces.erase(found);
    polish();
    Q_EMIT itemsChanged();
}

QRectF BarLayout::fillOf(const Piece &piece) const
{
    const QRectF stated = piece.stated->fill();
    return stated.isNull() ? QRectF(0, 0, piece.item->width(), m_fillHeight) : stated;
}

qreal BarLayout::closingGap(qreal gap, qreal before, qreal after)
{
    return std::min({gap, before, after});
}

qreal BarLayout::gapBetween(const Piece &before, const Piece &piece) const
{
    return closingGap(m_spacing + piece.stated->extraBefore(), before.item->width(),
                      piece.item->width());
}

void BarLayout::gather()
{
    m_row.clear();
    m_spans.clear();
    for (auto &[key, piece] : m_pieces) {
        piece.placedBefore = piece.placed;
        piece.placed = false;
    }
    for (std::size_t place = 0; place < PlaceCount; ++place)
        for (const Group &group : m_places[place])
            gatherGroup(static_cast<Place>(place), group);
}

void BarLayout::gatherGroup(Place place, const Group &group)
{
    Span span{.place = place, .first = m_row.size()};
    for (const QString &key : group) {
        Piece *piece = pieceOf(key);
        if (piece && isLaidOut(piece->item))
            m_row.push_back(piece);
    }
    span.end = m_row.size();
    if (span.end == span.first)
        return;
    measure(span);
    m_spans.push_back(span);
}

void BarLayout::measure(Span &span) const
{
    for (std::size_t at = span.first; at < span.end; ++at) {
        if (at > span.first)
            span.row += gapBetween(*m_row[at - 1], *m_row[at]);
        span.row += m_row[at]->item->width();
    }
    if (!m_drawn) {
        span.width = span.row;
        return;
    }
    const Piece &first = *m_row[span.first];
    const Piece &last = *m_row[span.end - 1];
    const QRectF firstFill = fillOf(first);
    const QRectF lastFill = fillOf(last);
    const qreal tail =
        (m_islandHeight - lastFill.height()) / 2 - (last.item->width() - lastFill.right());
    span.lead = (m_islandHeight - firstFill.height()) / 2 - firstFill.left();
    span.width = span.lead + span.row + tail;
}

BarLayout::Widths BarLayout::placeWidths()
{
    Widths widths{};
    const Span *before = nullptr;
    for (Span &span : m_spans) {
        qreal &reach = widths[span.place];
        if (before && before->place == span.place)
            reach += closingGap(m_spacing, before->width, span.width);
        span.x = reach;
        reach += span.width;
        before = &span;
    }
    return widths;
}

qreal BarLayout::middleStart(const Widths &widths) const
{
    const auto inMiddle = [](const Span &span) { return span.place == Middle; };
    const auto first = std::ranges::find_if(m_spans, inMiddle);
    if (first == m_spans.end())
        return width() / 2;
    const auto last = std::find_if(m_spans.rbegin(), m_spans.rend(), inMiddle);
    const qreal content = last->x + last->lead + last->row - first->lead;
    const qreal centred = (width() - content) / 2 - first->lead;
    const qreal earliest = m_side + widths[Left] + m_spacing;
    const qreal latest = width() - m_side - widths[Right] - widths[Middle] - m_spacing;
    return std::max(earliest, std::min(centred, latest));
}

qreal BarLayout::leastWidth(const Widths &widths) const
{
    qreal least = 2 * m_side;
    qreal gaps = -m_spacing;
    for (const qreal width : widths) {
        if (width <= 0)
            continue;
        least += width;
        gaps += m_spacing;
    }
    return least + std::max(gaps, 0.0);
}

bool BarLayout::settle(Span &span, qreal placeStart)
{
    const qreal start = placeStart + span.x;
    span.island =
        QRectF(start, std::round((height() - m_islandHeight) / 2), span.width, m_islandHeight);
    bool moved = false;
    qreal x = start + span.lead;
    for (std::size_t at = span.first; at < span.end; ++at) {
        Piece &piece = *m_row[at];
        if (at > span.first)
            x += gapBetween(*m_row[at - 1], piece);
        moved |= put(piece, x, span.island);
        x += piece.item->width();
    }
    return moved;
}

bool BarLayout::put(Piece &piece, qreal x, const QRectF &island)
{
    const qreal offset = piece.box.x() + (piece.glide ? piece.glide->value() : 0) - x;
    const QSizeF size = piece.item->size();
    const QRectF box(QPointF(x, std::round((height() - size.height()) / 2)), size);
    const bool moved = !piece.placedBefore || box != piece.box;
    piece.box = box;
    piece.island = island;
    piece.placed = true;
    if (m_rearranged && piece.placedBefore && !piece.held && (piece.glide || offset != 0))
        glideFrom(piece, offset, piece.landing ? m_landFeel : m_feel);
    show(piece);
    return moved;
}

void BarLayout::glideFrom(Piece &piece, qreal offset, QPointF feel)
{
    if (!piece.glide) {
        piece.glide = std::make_unique<Spring>(this);
        piece.glide->componentComplete();
        connect(piece.glide.get(), &Spring::valueChanged, this,
                [this, moving = &piece] { show(*moving); });
        connect(piece.glide.get(), &Spring::settled, this, [this, landed = &piece] {
            if (std::exchange(landed->landing, false))
                Q_EMIT settled(landed->key);
        });
    }
    piece.glide->setFeel(feel);
    piece.glide->setValue(offset);
}

void BarLayout::rest(Piece &piece)
{
    piece.landing = false;
    if (piece.glide)
        piece.glide->jump(0);
}

void BarLayout::show(Piece &piece)
{
    const qreal offset = piece.glide ? piece.glide->value() : 0;
    piece.item->setPosition({piece.held ? piece.heldX : piece.box.x() + offset, piece.box.y()});
    frame(piece);
}

void BarLayout::frame(Piece &piece)
{
    if (!piece.corners && !m_drawn)
        return;
    if (!piece.corners)
        piece.corners =
            qobject_cast<Concentric *>(qmlAttachedPropertiesObject<Concentric>(piece.item));
    piece.corners->setBounds(piece.island.translated(-piece.item->position()));
    piece.corners->setRadius(m_drawn ? m_islandHeight / 2 : -1);
}

void BarLayout::showIslands()
{
    m_boxes.clear();
    if (m_drawn)
        for (const Span &span : m_spans)
            m_boxes.push_back(span.island);
    m_islands.show(m_boxes);
}

void BarLayout::updatePolish()
{
    gather();
    const Widths widths = placeWidths();
    const Widths starts{m_side, middleStart(widths), width() - m_side - widths[Right]};
    bool moved = false;
    for (Span &span : m_spans)
        moved |= settle(span, starts[span.place]);
    for (auto &[key, piece] : m_pieces) {
        if (!piece.placedBefore || piece.placed)
            continue;
        rest(piece);
        moved = true;
    }
    m_row.clear();
    m_rearranged = false;
    setImplicitWidth(leastWidth(widths));
    showIslands();
    if (moved)
        Q_EMIT slotsChanged();
}
