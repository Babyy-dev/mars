#include "mathview.h"

#include <QCoreApplication>
#include <QPainter>
#include <algorithm>
#include <jkqtmathtext/jkqtmathtext.h>

namespace {

JKQTMathText &sharedTypesetter()
{
    static JKQTMathText *const typesetter = [] {
        auto *made = new JKQTMathText(QCoreApplication::instance());
        made->useXITS();
        return made;
    }();
    return *typesetter;
}

}

MathView::MathView(QQuickItem *parent)
    : QQuickPaintedItem(parent)
{
    setAntialiasing(true);
}

void MathView::setTex(const QString &tex)
{
    if (tex == m_tex)
        return;
    m_tex = tex;
    Q_EMIT texChanged();
    typeset();
}

void MathView::setColor(const QColor &color)
{
    if (color == m_color)
        return;
    m_color = color;
    Q_EMIT colorChanged();
    typeset();
}

void MathView::setFontFamily(const QString &fontFamily)
{
    if (fontFamily == m_fontFamily)
        return;
    m_fontFamily = fontFamily;
    Q_EMIT fontFamilyChanged();
    typeset();
}

void MathView::setPixelSize(qreal pixelSize)
{
    if (pixelSize == m_pixelSize)
        return;
    m_pixelSize = pixelSize;
    Q_EMIT pixelSizeChanged();
    typeset();
}

void MathView::componentComplete()
{
    QQuickPaintedItem::componentComplete();
    typeset();
}

void MathView::typeset()
{
    if (!isComponentComplete())
        return;
    m_picture = QPicture();
    m_natural = {};
    if (!m_tex.isEmpty() && m_pixelSize > 0) {
        JKQTMathText &typesetter = sharedTypesetter();
        typesetter.setFontRoman(m_fontFamily);
        typesetter.setFontMathRoman(m_fontFamily);
        typesetter.setFontSizePixels(m_pixelSize);
        typesetter.setFontColor(m_color);
        typesetter.parse(u'$' + m_tex + u'$');
        if (typesetter.getErrorList().isEmpty()) {
            QPainter recorder(&m_picture);
            const JKQTMathTextNodeSize size = typesetter.getSizeDetail(recorder);
            typesetter.draw(recorder, QPointF(0, size.baselineHeight));
            m_natural = QSizeF(size.width, size.overallHeight);
        }
    }
    setImplicitSize(m_natural.width(), m_natural.height());
    update();
}

void MathView::paint(QPainter *painter)
{
    if (m_natural.isEmpty())
        return;
    const qreal scale = std::min(1.0, height() / m_natural.height());
    painter->setRenderHints(QPainter::Antialiasing | QPainter::TextAntialiasing);
    painter->translate(width() - m_natural.width() * scale,
                       (height() - m_natural.height() * scale) / 2);
    painter->scale(scale, scale);
    painter->drawPicture(0, 0, m_picture);
}
