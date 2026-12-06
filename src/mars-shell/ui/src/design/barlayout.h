#pragma once

#include <QAbstractListModel>
#include <QPointF>
#include <QQuickItem>
#include <QRectF>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>
#include <QtQuick/private/qquickitemchangelistener_p.h>
#include <array>
#include <cstddef>
#include <map>
#include <memory>
#include <vector>

class BarLayout;
class Concentric;
class Spring;

class BarLayoutAttached : public QObject
{
    Q_OBJECT
    QML_ANONYMOUS
    Q_PROPERTY(
        qreal extraBefore READ extraBefore WRITE setExtraBefore NOTIFY extraBeforeChanged FINAL)
    Q_PROPERTY(QRectF fill READ fill WRITE setFill NOTIFY fillChanged FINAL)
public:
    explicit BarLayoutAttached(QObject *owner);

    qreal extraBefore() const { return m_extraBefore; }
    void setExtraBefore(qreal extraBefore);
    QRectF fill() const { return m_fill; }
    void setFill(const QRectF &fill);

Q_SIGNALS:
    void extraBeforeChanged();
    void fillChanged();

private:
    BarLayout *layout() const;

    qreal m_extraBefore = 0;
    QRectF m_fill;
};

class BarIslands : public QAbstractListModel
{
    Q_OBJECT
    QML_ANONYMOUS
public:
    using QAbstractListModel::QAbstractListModel;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;
    void show(const std::vector<QRectF> &boxes);

private:
    std::vector<QRectF> m_boxes;
};

class BarLayout : public QQuickItem, private QQuickItemChangeListener
{
    Q_OBJECT
    QML_ELEMENT
    QML_ATTACHED(BarLayoutAttached)
    Q_PROPERTY(QVariantMap places READ places WRITE setPlaces NOTIFY placesChanged FINAL)
    Q_PROPERTY(QStringList keys READ keys NOTIFY placesChanged FINAL)
    Q_PROPERTY(QStringList ends READ ends NOTIFY endsChanged FINAL)
    Q_PROPERTY(qreal spacing READ spacing WRITE setSpacing NOTIFY spacingChanged FINAL)
    Q_PROPERTY(qreal side READ side WRITE setSide NOTIFY sideChanged FINAL)
    Q_PROPERTY(bool drawn READ drawn WRITE setDrawn NOTIFY drawnChanged FINAL)
    Q_PROPERTY(qreal islandHeight READ islandHeight WRITE setIslandHeight NOTIFY islandHeightChanged
                   FINAL)
    Q_PROPERTY(qreal fillHeight READ fillHeight WRITE setFillHeight NOTIFY fillHeightChanged FINAL)
    Q_PROPERTY(QPointF feel READ feel WRITE setFeel NOTIFY feelChanged FINAL)
    Q_PROPERTY(QPointF landFeel READ landFeel WRITE setLandFeel NOTIFY landFeelChanged FINAL)
    Q_PROPERTY(QVariantMap items READ items NOTIFY itemsChanged FINAL)
    Q_PROPERTY(QVariantMap slots READ slotsByKey NOTIFY slotsChanged FINAL)
    Q_PROPERTY(BarIslands *islands READ islands CONSTANT FINAL)
public:
    explicit BarLayout(QQuickItem *parent = nullptr);
    ~BarLayout() override;
    static BarLayoutAttached *qmlAttachedProperties(QObject *owner);

    QVariantMap places() const;
    void setPlaces(const QVariantMap &places);
    QStringList keys() const;
    QStringList ends() const;
    qreal spacing() const { return m_spacing; }
    void setSpacing(qreal spacing);
    qreal side() const { return m_side; }
    void setSide(qreal side);
    bool drawn() const { return m_drawn; }
    void setDrawn(bool drawn);
    qreal islandHeight() const { return m_islandHeight; }
    void setIslandHeight(qreal islandHeight);
    qreal fillHeight() const { return m_fillHeight; }
    void setFillHeight(qreal fillHeight);
    QPointF feel() const { return m_feel; }
    void setFeel(QPointF feel);
    QPointF landFeel() const { return m_landFeel; }
    void setLandFeel(QPointF landFeel);
    QVariantMap items() const;
    QVariantMap slotsByKey() const;
    BarIslands *islands() { return &m_islands; }

    Q_INVOKABLE void adopt(const QString &key, QQuickItem *item);
    Q_INVOKABLE void hold(const QString &key, qreal x);
    Q_INVOKABLE void letGo(const QString &key, qreal speed);

Q_SIGNALS:
    void placesChanged();
    void endsChanged();
    void spacingChanged();
    void sideChanged();
    void drawnChanged();
    void islandHeightChanged();
    void fillHeightChanged();
    void feelChanged();
    void landFeelChanged();
    void itemsChanged();
    void slotsChanged();
    void settled(const QString &key);

protected:
    void componentComplete() override;
    void itemChange(ItemChange change, const ItemChangeData &data) override;
    void geometryChange(const QRectF &now, const QRectF &before) override;
    void updatePolish() override;

private:
    enum Place : std::size_t { Left, Middle, Right, PlaceCount };
    using Group = QStringList;
    using Groups = std::array<QList<Group>, PlaceCount>;

    struct Piece
    {
        QString key;
        QQuickItem *item = nullptr;
        BarLayoutAttached *stated = nullptr;
        Concentric *corners = nullptr;
        std::unique_ptr<Spring> glide;
        QRectF island;
        QRectF box;
        qreal heldX = 0;
        bool held = false;
        bool landing = false;
        bool placed = false;
        bool placedBefore = false;
    };

    struct Span
    {
        Place place = Left;
        std::size_t first = 0;
        std::size_t end = 0;
        qreal lead = 0;
        qreal row = 0;
        qreal width = 0;
        qreal x = 0;
        QRectF island;
    };

    using Widths = std::array<qreal, PlaceCount>;

    void itemGeometryChanged(QQuickItem *child, QQuickGeometryChange change,
                             const QRectF &before) override;
    void itemVisibilityChanged(QQuickItem *child) override;
    static bool isLaidOut(const QQuickItem *child);
    static qreal closingGap(qreal gap, qreal before, qreal after);
    Piece *pieceOf(const QString &key);
    void forget(const QQuickItem *item);
    QRectF fillOf(const Piece &piece) const;
    qreal gapBetween(const Piece &before, const Piece &piece) const;
    void gather();
    void gatherGroup(Place place, const Group &group);
    void measure(Span &span) const;
    Widths placeWidths();
    qreal middleStart(const Widths &widths) const;
    qreal leastWidth(const Widths &widths) const;
    bool settle(Span &span, qreal placeStart);
    bool put(Piece &piece, qreal x, const QRectF &island);
    void glideFrom(Piece &piece, qreal offset, QPointF feel);
    void rest(Piece &piece);
    void show(Piece &piece);
    void frame(Piece &piece);
    void showIslands();

    Groups m_places;
    std::map<QString, Piece> m_pieces;
    std::vector<Piece *> m_row;
    std::vector<Span> m_spans;
    std::vector<QRectF> m_boxes;
    BarIslands m_islands;
    QPointF m_feel;
    QPointF m_landFeel;
    qreal m_spacing = 0;
    qreal m_side = 0;
    qreal m_islandHeight = 0;
    qreal m_fillHeight = 0;
    bool m_drawn = false;
    bool m_rearranged = false;
};
