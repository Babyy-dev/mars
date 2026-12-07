#pragma once

#include <QAbstractListModel>
#include <QPointer>
#include <QRectF>
#include <QtQml/qqmlregistration.h>
#include <array>
#include <cstddef>
#include <vector>

#include "spring.h"

class BarFaces : public QAbstractListModel, public Animated
{
    Q_OBJECT
    QML_ANONYMOUS
    Q_PROPERTY(QString shape READ shape WRITE setShape NOTIFY shapeChanged FINAL)
    Q_PROPERTY(bool solid READ solid WRITE setSolid NOTIFY solidChanged FINAL)
    Q_PROPERTY(qreal glass READ glass WRITE setGlass NOTIFY glassChanged FINAL)
    Q_PROPERTY(qreal inset READ inset WRITE setInset NOTIFY insetChanged FINAL)
    Q_PROPERTY(qreal corner READ corner WRITE setCorner NOTIFY cornerChanged FINAL)
    Q_PROPERTY(qreal top READ top NOTIFY topChanged FINAL)
    Q_PROPERTY(qreal roomAbove READ roomAbove NOTIFY roomAboveChanged FINAL)
    Q_PROPERTY(qreal ground READ ground NOTIFY groundChanged FINAL)
public:
    explicit BarFaces(QObject *owner);
    ~BarFaces() override;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QString shape() const { return m_shape; }
    void setShape(const QString &shape);
    bool solid() const { return m_solid; }
    void setSolid(bool solid);
    qreal glass() const { return m_glass; }
    void setGlass(qreal glass);
    qreal inset() const { return m_inset; }
    void setInset(qreal inset);
    qreal corner() const { return m_corner; }
    void setCorner(qreal corner);
    qreal top() const { return m_top.value; }
    qreal roomAbove() const { return m_roomAbove; }
    qreal ground() const { return m_ground.value; }

    bool drawsIslands() const { return m_kind == Kind::Islands; }
    void place(const std::vector<QRectF> &islands, qreal width, qreal height);

    bool advance(double dt) override;
    bool finish() override;

Q_SIGNALS:
    void shapeChanged();
    void solidChanged();
    void glassChanged();
    void insetChanged();
    void cornerChanged();
    void topChanged();
    void roomAboveChanged();
    void groundChanged();

private:
    enum class Kind { Full, Floating, Islands };
    enum Part : std::size_t {
        Left,
        Right,
        ShownLeft,
        ShownRight,
        Top,
        Height,
        Corner,
        Edge,
        PartCount
    };

    struct Glide
    {
        double value = 0;
        double speed = 0;
        double target = 0;
    };

    using Face = std::array<Glide, PartCount>;
    using Aim = std::array<qreal, PartCount>;

    static Kind kindOf(const QString &shape);
    static double settledWithin(std::size_t part);
    static bool settle(Glide &glide);
    static Aim aimAt(const QRectF &box, qreal corner, qreal edge);
    static Aim valuesOf(const Face &face);
    static Face landedAt(const Aim &aim);
    static Face cutFrom(const Face &whole, const Aim &tile);
    Aim wholeAim(qreal width, qreal height) const;
    Aim tileOf(const Aim &whole, std::size_t at) const;
    void cutAt(qreal x);
    void aimIslands(const std::vector<QRectF> &islands);
    void aimTiles();
    void aimRows();
    void snap(const std::vector<QRectF> &islands);
    void placeIslands(const std::vector<QRectF> &islands, bool reshaped);
    void placeWhole(bool reshaped);
    void split(const std::vector<QRectF> &islands);
    void fit(std::size_t count);
    void glideFaces(double dt);
    void land();
    void arrive();
    void collapse();
    void aimGround(bool fades);
    void setRoomAbove(qreal roomAbove);
    void start();

    std::vector<Face> m_rows;
    std::vector<Aim> m_aims;
    std::vector<qreal> m_cuts;
    Aim m_whole{};
    Glide m_top;
    Glide m_ground{1, 0, 1};
    QString m_shape;
    Kind m_kind = Kind::Full;
    Kind m_placedKind = Kind::Full;
    qreal m_glass = 1;
    qreal m_inset = 0;
    qreal m_corner = 0;
    qreal m_roomAbove = 0;
    double m_glideK = 0;
    double m_glideC = 0;
    double m_fadeK = 0;
    double m_fadeC = 0;
    bool m_solid = true;
    bool m_shapeKnown = false;
    bool m_merging = false;
    bool m_gliding = false;
    bool m_running = false;
    QPointer<FrameClock> m_clock;
};
