#include "concentric.h"

#include <QQmlEngine>
#include <algorithm>

#include "roundedbox.h"

namespace {

constexpr char kSurfaceContent[] = "contentItem";

std::vector<Concentric *> &nestedItems()
{
    static std::vector<Concentric *> nested;
    return nested;
}

}

template <typename Sender, typename Signal>
void Concentric::link(const Sender *sender, Signal signal, void (Concentric::*slot)())
{
    m_links.push_back(connect(sender, signal, this, slot));
}

void Concentric::unlink()
{
    for (const QMetaObject::Connection &each : m_links)
        disconnect(each);
    m_links.clear();
}

Concentric::Concentric(QQuickItem *item)
    : QObject(item)
    , m_item(item)
{
    if (auto *box = qobject_cast<RoundedBox *>(item))
        box->followCorners(this);
}

Concentric::~Concentric() { std::erase(nestedItems(), this); }

Concentric *Concentric::qmlAttachedProperties(QObject *object)
{
    if (auto *item = qobject_cast<QQuickItem *>(object))
        return new Concentric(item);
    auto *content = object->property(kSurfaceContent).value<QQuickItem *>();
    if (!content)
        return nullptr;
    return static_cast<Concentric *>(qmlAttachedPropertiesObject<Concentric>(content));
}

void Concentric::setRadius(qreal radius)
{
    if (radius == m_radius)
        return;
    const bool wasContainer = isContainer();
    m_radius = radius;
    Q_EMIT radiusChanged();
    if (isContainer() && !wasContainer)
        adoptNestedItems();
}

void Concentric::setMinimum(qreal minimum)
{
    if (minimum == m_minimum)
        return;
    const bool wasNested = isNested();
    m_minimum = minimum;
    Q_EMIT minimumChanged();
    if (isNested() && wasNested) {
        recompute();
    } else if (isNested()) {
        nestedItems().push_back(this);
        resolve();
    } else if (wasNested) {
        unlink();
        m_container = nullptr;
        std::erase(nestedItems(), this);
    }
}

QRectF Concentric::bounds() const
{
    return m_bounds.value_or(QRectF(0, 0, m_item->width(), m_item->height()));
}

void Concentric::setBounds(const QRectF &bounds)
{
    if (m_bounds == bounds)
        return;
    m_bounds = bounds;
    Q_EMIT boundsChanged();
}

qreal Concentric::largest() const { return std::ranges::max(m_corners); }

Concentric *Concentric::declaredContainer(const QQuickItem *item)
{
    auto *declared =
        static_cast<Concentric *>(qmlAttachedPropertiesObject<Concentric>(item, false));
    return declared && declared->isContainer() ? declared : nullptr;
}

std::vector<QQuickItem *> Concentric::pathToContainer()
{
    std::vector<QQuickItem *> path{m_item};
    m_container = nullptr;
    for (QQuickItem *above = m_item->parentItem(); above; above = above->parentItem()) {
        m_container = declaredContainer(above);
        if (m_container)
            break;
        path.push_back(above);
    }
    return path;
}

void Concentric::resolve()
{
    unlink();
    const std::vector<QQuickItem *> path = pathToContainer();
    for (QQuickItem *step : path)
        link(step, &QQuickItem::parentChanged, &Concentric::resolve);
    if (!m_item->parentItem())
        return;
    if (m_container)
        followContainer(path);
    recompute();
}

void Concentric::followContainer(const std::vector<QQuickItem *> &path)
{
    for (QQuickItem *step : path) {
        link(step, &QQuickItem::xChanged, &Concentric::recompute);
        link(step, &QQuickItem::yChanged, &Concentric::recompute);
    }
    for (QQuickItem *sized : {m_item, m_container->m_item}) {
        link(sized, &QQuickItem::widthChanged, &Concentric::recompute);
        link(sized, &QQuickItem::heightChanged, &Concentric::recompute);
    }
    link(m_container.data(), &Concentric::radiusChanged, &Concentric::containerRadiusChanged);
    link(m_container.data(), &Concentric::boundsChanged, &Concentric::recompute);
}

void Concentric::containerRadiusChanged()
{
    if (m_container->isContainer())
        recompute();
    else
        resolve();
}

void Concentric::adoptNestedItems()
{
    const std::vector<Concentric *> nested = nestedItems();
    for (Concentric *each : nested) {
        if (m_item->isAncestorOf(each->m_item))
            each->resolve();
    }
}

void Concentric::recompute()
{
    if (m_container && !m_container->m_item->isAncestorOf(m_item))
        return;
    const Radii corners =
        m_container ? cornersInContainer() : Radii{m_minimum, m_minimum, m_minimum, m_minimum};
    if (corners == m_corners)
        return;
    m_corners = corners;
    Q_EMIT cornersChanged();
}

Concentric::Radii Concentric::cornersInContainer() const
{
    const QRectF box = m_container->bounds();
    QPointF offset;
    for (const QQuickItem *step = m_item; step != m_container->m_item; step = step->parentItem())
        offset += step->position();
    const qreal left = offset.x() - box.left();
    const qreal top = offset.y() - box.top();
    const qreal right = box.right() - offset.x() - m_item->width();
    const qreal bottom = box.bottom() - offset.y() - m_item->height();
    const qreal outer = m_container->m_radius;
    const auto corner = [this, outer](qreal across, qreal down) {
        return std::max(m_minimum, outer - std::max({across, down, 0.0}));
    };
    return {corner(left, top), corner(right, top), corner(right, bottom), corner(left, bottom)};
}
