#pragma once

#include <QColor>
#include <QImage>
#include <QQuickPaintedItem>
#include <QtQml/qqmlregistration.h>

class OsdIcon : public QQuickPaintedItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString base MEMBER m_base WRITE setBase NOTIFY baseChanged)
    Q_PROPERTY(double level MEMBER m_level WRITE setLevel NOTIFY levelChanged)
    Q_PROPERTY(double muted MEMBER m_muted WRITE setMuted NOTIFY mutedChanged)
    Q_PROPERTY(double slash MEMBER m_slash WRITE setSlash NOTIFY slashChanged)
    Q_PROPERTY(bool slashable MEMBER m_slashable WRITE setSlashable NOTIFY slashableChanged)
    Q_PROPERTY(QColor color MEMBER m_color WRITE setColor NOTIFY colorChanged)
public:
    static constexpr int kSize = 22;
    explicit OsdIcon(QQuickItem *parent = nullptr);
    void paint(QPainter *p) override;

    void setBase(const QString &v);
    void setLevel(double v);
    void setMuted(double v);
    void setSlash(double v);
    void setSlashable(bool v);
    void setColor(const QColor &v);

Q_SIGNALS:
    void baseChanged();
    void levelChanged();
    void mutedChanged();
    void slashChanged();
    void slashableChanged();
    void colorChanged();

private:
    QImage tintedThemeIcon(double dpr);

    QString m_base;
    double m_level = 0, m_muted = 0, m_slash = 0;
    bool m_slashable = false;
    QColor m_color = Qt::white;
    QImage m_tintedThemeIcon;
};
