#pragma once

#include <QColor>
#include <QPicture>
#include <QSizeF>
#include <QString>
#include <QtQml/qqmlregistration.h>
#include <QtQuick/QQuickPaintedItem>

class MathView : public QQuickPaintedItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString tex READ tex WRITE setTex NOTIFY texChanged)
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorChanged)
    Q_PROPERTY(QString fontFamily READ fontFamily WRITE setFontFamily NOTIFY fontFamilyChanged)
    Q_PROPERTY(qreal pixelSize READ pixelSize WRITE setPixelSize NOTIFY pixelSizeChanged)
public:
    explicit MathView(QQuickItem *parent = nullptr);

    const QString &tex() const { return m_tex; }
    void setTex(const QString &tex);
    const QColor &color() const { return m_color; }
    void setColor(const QColor &color);
    const QString &fontFamily() const { return m_fontFamily; }
    void setFontFamily(const QString &fontFamily);
    qreal pixelSize() const { return m_pixelSize; }
    void setPixelSize(qreal pixelSize);

    void paint(QPainter *painter) override;

Q_SIGNALS:
    void texChanged();
    void colorChanged();
    void fontFamilyChanged();
    void pixelSizeChanged();

protected:
    void componentComplete() override;

private:
    void typeset();

    QString m_tex;
    QColor m_color;
    QString m_fontFamily;
    qreal m_pixelSize = 0;
    QPicture m_picture;
    QSizeF m_natural;
};
