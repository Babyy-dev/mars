#pragma once

#include <QObject>
#include <QQuickImageProvider>
#include <QtQml/qqmlregistration.h>

class QJSEngine;
class QQmlEngine;

class IconProvider : public QQuickImageProvider
{
public:
    IconProvider() : QQuickImageProvider(QQuickImageProvider::Pixmap) {}
    QPixmap requestPixmap(const QString &id, QSize *size, const QSize &requested) override;
};

class IconTheme : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
public:
    static IconTheme *create(QQmlEngine *, QJSEngine *);
    static void setup();

    Q_INVOKABLE bool has(const QString &name) const;
    Q_INVOKABLE QString first(const QVariant &names) const;

private:
    explicit IconTheme(QObject *parent = nullptr) : QObject(parent) {}
};
