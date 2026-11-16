#pragma once

#include <QObject>
#include <QQmlListProperty>
#include <QQmlParserStatus>
#include <QQuickItem>
#include <QQuickWindow>
#include <QtQml/qqmlregistration.h>

class AppSurface : public QObject, public QQmlParserStatus
{
    Q_OBJECT
    QML_ELEMENT
    Q_INTERFACES(QQmlParserStatus)
    Q_CLASSINFO("DefaultProperty", "data")
    Q_PROPERTY(QQmlListProperty<QObject> data READ data)
    Q_PROPERTY(QQuickItem *contentItem READ contentItem CONSTANT)
    Q_PROPERTY(QString name READ name WRITE setName NOTIFY nameChanged)
    Q_PROPERTY(QString title READ title WRITE setTitle NOTIFY titleChanged)
    Q_PROPERTY(int implicitWidth READ implicitWidth WRITE setImplicitWidth NOTIFY sizeChanged)
    Q_PROPERTY(int implicitHeight READ implicitHeight WRITE setImplicitHeight NOTIFY sizeChanged)
    Q_PROPERTY(int width READ width NOTIFY sizeChanged)
    Q_PROPERTY(int height READ height NOTIFY sizeChanged)
    Q_PROPERTY(bool shown READ shown WRITE setShown NOTIFY shownChanged)
    Q_PROPERTY(bool active READ active NOTIFY activeChanged)
    Q_PROPERTY(QQuickWindow *window READ window NOTIFY windowChanged)
public:
    explicit AppSurface(QObject *parent = nullptr);
    ~AppSurface() override;

    QQmlListProperty<QObject> data();
    QQuickItem *contentItem() const { return m_content; }
    QString name() const { return m_name; }
    void setName(const QString &n);
    QString title() const { return m_title; }
    void setTitle(const QString &t);
    int implicitWidth() const { return m_size.width(); }
    int implicitHeight() const { return m_size.height(); }
    void setImplicitWidth(int w);
    void setImplicitHeight(int h);
    int width() const;
    int height() const;
    bool shown() const { return m_shown; }
    void setShown(bool s);
    bool active() const;
    QQuickWindow *window() const { return m_window; }

    Q_INVOKABLE void raise();

    void classBegin() override {}
    void componentComplete() override;

Q_SIGNALS:
    void nameChanged();
    void titleChanged();
    void sizeChanged();
    void shownChanged();
    void activeChanged();
    void windowChanged();
    void closed();

protected:
    bool eventFilter(QObject *o, QEvent *e) override;

private:
    static void dataAppend(QQmlListProperty<QObject> *, QObject *);
    static qsizetype dataCount(QQmlListProperty<QObject> *);
    static QObject *dataAt(QQmlListProperty<QObject> *, qsizetype);
    static void dataClear(QQmlListProperty<QObject> *);
    void sync();
    void createWindow();
    void destroyWindow();

    QQuickItem *m_content;
    QList<QObject *> m_data;
    QString m_name, m_title;
    QSize m_size{800, 600};
    QSize m_last;
    bool m_shown = false, m_complete = false;
    QQuickWindow *m_window = nullptr;
};
