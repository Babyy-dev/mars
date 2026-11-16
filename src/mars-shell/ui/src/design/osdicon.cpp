#include "osdicon.h"

#include <QIcon>
#include <QPainter>
#include <QPainterPath>
#include <QQuickWindow>
#include <cmath>

namespace {

constexpr double kPi = M_PI;

double smoothstep(double a, double b, double x)
{
    const double t = std::clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3 - 2 * t);
}

enum class Turning { Clockwise, CounterClockwise };

void cairoArc(QPainterPath &path, double cx, double cy, double r, double a0, double a1,
              Turning turning = Turning::Clockwise)
{
    if (turning == Turning::Clockwise) {
        while (a1 < a0)
            a1 += 2 * kPi;
    } else {
        while (a1 > a0)
            a1 -= 2 * kPi;
    }
    const int n = std::max(8, int(std::ceil(std::abs(a1 - a0) / (kPi / 32))));
    for (int i = 0; i <= n; ++i) {
        const double a = a0 + (a1 - a0) * i / n;
        const QPointF pt(cx + r * std::cos(a), cy + r * std::sin(a));
        if (i == 0 && path.elementCount() == 0)
            path.moveTo(pt);
        else
            path.lineTo(pt);
    }
}

QPainterPath slashPath(double t)
{
    QPainterPath p;
    p.moveTo(3.5, 3.5);
    p.lineTo(3.5 + 16 * t, 3.5 + 16 * t);
    return p;
}

QPen pen(const QColor &c, double w)
{
    QPen p(c, w);
    p.setCapStyle(Qt::RoundCap);
    p.setJoinStyle(Qt::RoundJoin);
    return p;
}

QColor withAlpha(QColor c, double a)
{
    c.setAlphaF(float(std::clamp(a, 0.0, 1.0) * c.alphaF()));
    return c;
}

void slashWithGap(QPainter &p, const QColor &fg, double t)
{
    p.setCompositionMode(QPainter::CompositionMode_DestinationOut);
    p.strokePath(slashPath(t), pen(Qt::black, 4.6));
    p.setCompositionMode(QPainter::CompositionMode_SourceOver);
    p.strokePath(slashPath(t), pen(fg, 1.8));
}

void speaker(QPainter &p, const QColor &fg, double level, double muted)
{
    QPainterPath body;
    body.moveTo(2.5, 8.6);
    body.lineTo(6.2, 8.6);
    body.lineTo(10.6, 4.6);
    body.lineTo(10.6, 17.4);
    body.lineTo(6.2, 13.4);
    body.lineTo(2.5, 13.4);
    body.closeSubpath();
    p.fillPath(body, fg);
    p.strokePath(body, pen(fg, 1.4));
    const double radii[3] = {3.6, 6.6, 9.6};
    for (int i = 0; i < 3; ++i) {
        const double lit = level > 0.004 ? smoothstep(i / 3.0 - 0.02, i / 3.0 + 0.14, level) : 0.0;
        const double alpha = (0.22 + 0.78 * lit) * (1 - muted);
        if (alpha <= 0.01)
            continue;
        const double span = 0.78 - 0.06 * i;
        QPainterPath wave;
        cairoArc(wave, 11.2, 11, radii[i], -span, span);
        p.strokePath(wave, pen(withAlpha(fg, alpha), 1.8));
    }
    if (muted > 0.01)
        slashWithGap(p, fg, muted);
}

void rays(QPainter &p, const QColor &c, double cx, double cy, double inner, double length, int n,
          double from)
{
    QPainterPath r;
    for (int i = 0; i < n; ++i) {
        const double a = from + i * kPi / 4;
        r.moveTo(cx + inner * std::cos(a), cy + inner * std::sin(a));
        r.lineTo(cx + (inner + length) * std::cos(a), cy + (inner + length) * std::sin(a));
    }
    p.strokePath(r, pen(c, 1.8));
}

void sun(QPainter &p, const QColor &fg, double level)
{
    level = std::clamp(level, 0.0, 1.0);
    const double c = OsdIcon::kSize / 2.0;
    QPainterPath disc;
    disc.addEllipse(QPointF(c, c), 3.4 + 0.8 * level, 3.4 + 0.8 * level);
    p.fillPath(disc, fg);
    rays(p, withAlpha(fg, 0.45 + 0.55 * level), c, c, 6.6, 1.2 + 2.8 * level, 8, 0);
}

void keyboardLight(QPainter &p, const QColor &fg, double level)
{
    level = std::clamp(level, 0.0, 1.0);
    const double cx = OsdIcon::kSize / 2.0, cy = 13.2;
    QPainterPath half;
    cairoArc(half, cx, cy, 2.8 + 0.7 * level, kPi, 2 * kPi);
    half.closeSubpath();
    p.fillPath(half, fg);
    QPainterPath keys;
    for (auto [x0, x1] : {std::pair{3.5, 6.5}, {9.5, 12.5}, {15.5, 18.5}}) {
        keys.moveTo(x0, 18.4);
        keys.lineTo(x1, 18.4);
    }
    p.strokePath(keys, pen(fg, 1.8));
    rays(p, withAlpha(fg, 0.35 + 0.65 * level), cx, cy, 5.6, 1.0 + 2.6 * level, 5, kPi);
}

QPainterPath padlockBodyWithKeyhole()
{
    QPainterPath body;
    const double x0 = 4, y0 = 10, x1 = 18, y1 = 19.5, r = 2.4;
    cairoArc(body, x1 - r, y0 + r, r, -kPi / 2, 0);
    cairoArc(body, x1 - r, y1 - r, r, 0, kPi / 2);
    cairoArc(body, x0 + r, y1 - r, r, kPi / 2, kPi);
    cairoArc(body, x0 + r, y0 + r, r, kPi, 3 * kPi / 2);
    body.closeSubpath();
    QPainterPath keyhole;
    keyhole.addEllipse(QPointF(11.0, 14.2), 1.4, 1.4);
    keyhole.addRect(10.4, 14.2, 1.2, 2.6);
    return body.subtracted(keyhole.simplified());
}

void padlock(QPainter &p, const QColor &fg, double opened)
{
    p.fillPath(padlockBodyWithKeyhole(), fg);
    const double lift = 3.2 * std::clamp(opened, -0.15, 1.2);
    const double top = 7.0 - lift;
    QPainterPath shackle;
    shackle.moveTo(15.0, 10.0);
    shackle.lineTo(15.0, top);
    cairoArc(shackle, 11.0, top, 4.0, 0, kPi, Turning::CounterClockwise);
    shackle.lineTo(7.0, 10.0 - lift);
    p.strokePath(shackle, QPen(fg, 1.9, Qt::SolidLine, Qt::RoundCap, Qt::MiterJoin));
}

}

OsdIcon::OsdIcon(QQuickItem *parent) : QQuickPaintedItem(parent)
{
    setImplicitSize(kSize, kSize);
    setAntialiasing(true);
}

QImage OsdIcon::tintedThemeIcon(double dpr)
{
    const int px = int(std::ceil(kSize * dpr));
    if (!m_tintedThemeIcon.isNull() && m_tintedThemeIcon.width() == px)
        return m_tintedThemeIcon;
    QImage img(px, px, QImage::Format_ARGB32_Premultiplied);
    img.fill(Qt::transparent);
    const QIcon icon = QIcon::fromTheme(m_base);
    if (!icon.isNull()) {
        QPainter q(&img);
        q.drawPixmap(QRect(0, 0, px, px), icon.pixmap(QSize(px, px)));
        q.setCompositionMode(QPainter::CompositionMode_SourceIn);
        q.fillRect(img.rect(), m_color);
    }
    img.setDevicePixelRatio(dpr);
    m_tintedThemeIcon = img;
    return m_tintedThemeIcon;
}

void OsdIcon::paint(QPainter *painter)
{
    const double dpr = window() ? window()->effectiveDevicePixelRatio() : 1.0;
    const int px = int(std::ceil(kSize * dpr));
    QImage layer(px, px, QImage::Format_ARGB32_Premultiplied);
    layer.fill(Qt::transparent);
    layer.setDevicePixelRatio(dpr);
    {
        QPainter p(&layer);
        p.setRenderHint(QPainter::Antialiasing);
        if (m_base == u"speaker")
            speaker(p, m_color, m_level, std::clamp(m_muted, 0.0, 1.0));
        else if (m_base == u"sun")
            sun(p, m_color, m_level);
        else if (m_base == u"padlock")
            padlock(p, m_color, m_slash);
        else if (m_base == u"keyboard-brightness-symbolic")
            keyboardLight(p, m_color, m_level);
        else if (!m_base.isEmpty()) {
            p.drawImage(QRectF(0, 0, kSize, kSize), tintedThemeIcon(dpr));
            const double t = std::clamp(m_slash, 0.0, 1.0);
            if (m_slashable && t > 0.01)
                slashWithGap(p, m_color, t);
        }
    }
    painter->drawImage(QRectF(0, 0, kSize, kSize), layer);
}

void OsdIcon::setBase(const QString &v)
{
    if (v == m_base)
        return;
    m_base = v;
    m_tintedThemeIcon = {};
    update();
    Q_EMIT baseChanged();
}

void OsdIcon::setLevel(double v)
{
    if (v == m_level)
        return;
    m_level = v;
    update();
    Q_EMIT levelChanged();
}

void OsdIcon::setMuted(double v)
{
    if (v == m_muted)
        return;
    m_muted = v;
    update();
    Q_EMIT mutedChanged();
}

void OsdIcon::setSlash(double v)
{
    if (v == m_slash)
        return;
    m_slash = v;
    update();
    Q_EMIT slashChanged();
}

void OsdIcon::setSlashable(bool v)
{
    if (v == m_slashable)
        return;
    m_slashable = v;
    update();
    Q_EMIT slashableChanged();
}

void OsdIcon::setColor(const QColor &v)
{
    if (v == m_color)
        return;
    m_color = v;
    m_tintedThemeIcon = {};
    update();
    Q_EMIT colorChanged();
}
