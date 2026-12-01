#include "calculatorstart.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QDBusReply>
#include <QDBusVariant>
#include <QFileInfo>

#include "calculatorupdate.h"

using namespace Qt::StringLiterals;

namespace {

constexpr QStringView kUpdatedMarker = u"/run/mars/calculator-updated";
constexpr QStringView kRebuildUnit = u"mars-calculator-rebuild.service";
constexpr QStringView kSystemd = u"org.freedesktop.systemd1";
constexpr QStringView kRunning = u"activating";

QDBusMessage systemdCall(const QString &path, const QString &interface, const QString &method)
{
    return QDBusMessage::createMethodCall(kSystemd.toString(), path, interface, method);
}

bool rebuildRunning()
{
    QDBusConnection bus = QDBusConnection::sessionBus();
    QDBusMessage getUnit = systemdCall(u"/org/freedesktop/systemd1"_s,
                                       u"org.freedesktop.systemd1.Manager"_s, u"GetUnit"_s);
    getUnit << kRebuildUnit.toString();
    const QDBusReply<QDBusObjectPath> unit = bus.call(getUnit);
    if (!unit.isValid())
        return false;
    QDBusMessage getState =
        systemdCall(unit.value().path(), u"org.freedesktop.DBus.Properties"_s, u"Get"_s);
    getState << u"org.freedesktop.systemd1.Unit"_s << u"ActiveState"_s;
    const QDBusReply<QDBusVariant> state = bus.call(getState);
    return state.isValid() && state.value().variant().toString() == kRunning;
}

}

bool CalculatorStart::beingUpdated(const QString &loadError) const
{
    const calculator_update::UpdateState update{
        .markerWritten = QFileInfo::exists(kUpdatedMarker.toString()),
        .rebuildRunning = rebuildRunning(),
    };
    return calculator_update::waitsForRebuild(loadError, update);
}
