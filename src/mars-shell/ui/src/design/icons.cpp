#include "icons.h"

#include <QDir>
#include <QFileInfo>
#include <QIcon>
#include <QSettings>
#include <QStandardPaths>

using namespace Qt::StringLiterals;

namespace {

constexpr QSize kUnrequestedIconSize(64, 64);

QString gtkIconThemeName()
{
    const QString settingsFile =
        QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation)
        + u"/gtk-4.0/settings.ini"_s;
    if (QFileInfo::exists(settingsFile)) {
        const QSettings settings(settingsFile, QSettings::IniFormat);
        const QString name = settings.value(u"Settings/gtk-icon-theme-name"_s).toString();
        if (!name.isEmpty())
            return name;
    }
    return u"Adwaita"_s;
}

QIcon lookup(const QString &name)
{
    if (name.startsWith(u'/'))
        return QFileInfo::exists(name) ? QIcon(name) : QIcon();
    return QIcon::fromTheme(name);
}

}

void IconTheme::setup()
{
    const QString name = gtkIconThemeName();
    QStringList paths = QIcon::themeSearchPaths();
    const QString local = QDir::homePath() + u"/.local/share/icons"_s;
    if (!paths.contains(local))
        paths.prepend(local);
    QIcon::setThemeSearchPaths(paths);
    QIcon::setThemeName(name);
    QIcon::setFallbackThemeName(u"hicolor"_s);
    QStringList pix = QIcon::fallbackSearchPaths();
    pix << u"/usr/share/pixmaps"_s;
    QIcon::setFallbackSearchPaths(pix);
}

QPixmap IconProvider::requestPixmap(const QString &id, QSize *size, const QSize &requested)
{
    const QString name = QUrl::fromPercentEncoding(id.toUtf8());
    const QSize want =
        requested.isValid() && !requested.isEmpty() ? requested : kUnrequestedIconSize;
    const QIcon icon = lookup(name);
    QPixmap pm = icon.isNull() ? QPixmap() : icon.pixmap(want);
    if (!pm.isNull() && pm.size() != want)
        pm = pm.scaled(want, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    if (size)
        *size = pm.size();
    return pm;
}

IconTheme *IconTheme::create(QQmlEngine *, QJSEngine *)
{
    return new IconTheme;
}

bool IconTheme::has(const QString &name) const
{
    if (name.isEmpty())
        return false;
    if (name.startsWith(u'/'))
        return QFileInfo::exists(name);
    return QIcon::hasThemeIcon(name);
}

QString IconTheme::first(const QVariant &names) const
{
    for (const QVariant &v : names.toList()) {
        const QString n = v.toString();
        if (has(n))
            return n;
    }
    return {};
}
