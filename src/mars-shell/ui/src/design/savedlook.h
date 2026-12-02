#pragma once

#include <QQmlEngine>
#include <QQuickItem>
#include <QVariantMap>
#include <memory>

class SavedLookEngine : public QQmlEngine
{
    Q_OBJECT
public:
    explicit SavedLookEngine(QObject *parent = nullptr);
};

class SavedLook : public QQuickItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
    Q_PROPERTY(QString scene READ scene WRITE setScene NOTIFY sceneChanged)
    Q_PROPERTY(QVariantMap properties READ properties WRITE setProperties NOTIFY propertiesChanged)
public:
    explicit SavedLook(QQuickItem *parent = nullptr);
    ~SavedLook() override;

    bool active() const { return m_active; }
    void setActive(bool active);
    QString scene() const { return m_scene; }
    void setScene(const QString &scene);
    QVariantMap properties() const { return m_properties; }
    void setProperties(const QVariantMap &properties);

protected:
    void componentComplete() override;

Q_SIGNALS:
    void activeChanged();
    void sceneChanged();
    void propertiesChanged();

private:
    void rebuild();
    void build();
    void dropScene();

    bool m_active = false;
    QString m_scene;
    QVariantMap m_properties;
    std::unique_ptr<SavedLookEngine> m_engine;
    std::unique_ptr<QQuickItem> m_root;
};
