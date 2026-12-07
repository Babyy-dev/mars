#include "qmlhotreload.h"

#include <QDir>
#include <QDirIterator>
#include <QFileInfo>
#include <QCoreApplication>
#include <QFile>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <cstdio>

using namespace Qt::StringLiterals;

namespace {

constexpr int kDebounceMs = 150;

QStringList moduleEntries()
{
    QFile resource(u":/qt/qml/Mars/qmldir"_s);
    QStringList entries;
    if (!resource.open(QIODevice::ReadOnly))
        return entries;
    for (const QString &line : QString::fromUtf8(resource.readAll()).split(u'\n'))
        if (line.contains(u".qml"_s))
            entries.append(line);
    return entries;
}

QString mirrorModule(const QString &sourceRoot)
{
    const QString root =
        QDir::tempPath() + u"/mars-ui-qml-%1"_s.arg(QCoreApplication::applicationPid());
    const QString moduleRoot = root + u"/Mars/qml"_s;
    const QStringList entries = moduleEntries();
    QDirIterator it(sourceRoot, QDir::Dirs | QDir::NoDotAndDotDot, QDirIterator::Subdirectories);
    QStringList dirs{QString()};
    while (it.hasNext())
        dirs.append(QDir(sourceRoot).relativeFilePath(it.next()));
    for (const QString &dir : std::as_const(dirs)) {
        const QString mirror = dir.isEmpty() ? moduleRoot : moduleRoot + u"/"_s + dir;
        QDir().mkpath(mirror);
        const QString source = dir.isEmpty() ? sourceRoot : sourceRoot + u"/"_s + dir;
        for (const QFileInfo &file :
             QDir(source).entryInfoList({u"*.qml"_s, u"*.js"_s}, QDir::Files))
            QFile::link(file.absoluteFilePath(), mirror + u"/"_s + file.fileName());
        QFile qmldir(mirror + u"/qmldir"_s);
        if (!qmldir.open(QIODevice::WriteOnly | QIODevice::Truncate))
            continue;
        qmldir.write("import Mars\n");
        for (const QString &entry : entries) {
            QStringList words = entry.split(u' ');
            words.last() = QDir(mirror).relativeFilePath(
                root + u"/Mars/"_s + words.last());
            qmldir.write(words.join(u' ').toUtf8() + '\n');
        }
    }
    QFile module(root + u"/Mars/qmldir"_s);
    if (module.open(QIODevice::WriteOnly | QIODevice::Truncate))
        module.write(("module Mars\n" + entries.join(u'\n') + "\n").toUtf8());
    return root;
}

void log(const QString &line)
{
    std::fprintf(stderr, "mars-ui: %s\n", qPrintable(line));
}

}

bool QmlHotReload::requested()
{
    return MARS_UI_RIG && qEnvironmentVariableIsSet("MARS_UI_QML_DIR");
}

QmlHotReload::QmlHotReload(QQmlApplicationEngine *engine, const QString &root, QObject *parent)
    : QObject(parent)
    , m_engine(engine)
    , m_rootType(root)
    , m_sourceRoot(QDir(qEnvironmentVariable("MARS_UI_QML_DIR")).absolutePath())
{
    m_mirror = mirrorModule(m_sourceRoot);
    m_engine->addImportPath(m_mirror);
    m_debounce.setSingleShot(true);
    m_debounce.setInterval(kDebounceMs);
    connect(&m_debounce, &QTimer::timeout, this, &QmlHotReload::reload);
    connect(&m_watcher, &QFileSystemWatcher::fileChanged, this, [this](const QString &path) {
        m_changed = QFileInfo(path).fileName();
        m_debounce.start();
    });
    connect(&m_watcher, &QFileSystemWatcher::directoryChanged, this, [this](const QString &path) {
        m_changed = QFileInfo(path).fileName();
        m_debounce.start();
    });
}

QmlHotReload::~QmlHotReload()
{
    QDir(m_mirror).removeRecursively();
}

bool QmlHotReload::start()
{
    watchTree();
    QQmlComponent component(m_engine, u"Mars", m_rootType);
    m_root = component.create();
    if (!m_root)
        log(u"qml error: %1"_s.arg(component.errorString()));
    return m_root;
}

void QmlHotReload::watchTree()
{
    QStringList paths;
    QDirIterator it(m_sourceRoot, QDir::Dirs | QDir::Files | QDir::NoDotAndDotDot,
                    QDirIterator::Subdirectories);
    paths.append(m_sourceRoot);
    while (it.hasNext()) {
        const QString path = it.next();
        if (it.fileInfo().isDir() || path.endsWith(u".qml") || path.endsWith(u".js"))
            paths.append(path);
    }
    const QStringList missing = m_watcher.addPaths(paths);
    Q_UNUSED(missing);
}

void QmlHotReload::reload()
{
    watchTree();
    m_engine->clearComponentCache();
    QQmlComponent component(m_engine, u"Mars", m_rootType);
    QObject *fresh = component.create();
    if (!fresh) {
        log(u"qml error: reload after %1 failed, keeping the running UI\n%2"_s.arg(
            m_changed, component.errorString()));
        return;
    }
    delete m_root.data();
    m_root = fresh;
    log(u"qml: reloaded after %1"_s.arg(m_changed));
}
