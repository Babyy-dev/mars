pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: appear

    property bool shown: false
    property alias origin: presence.origin
    property alias lift: presence.lift
    property alias shrink: presence.shrink
    default property alias content: presence.content

    visible: false
    implicitWidth: presence.implicitWidth
    implicitHeight: presence.implicitHeight
    width: implicitWidth
    height: implicitHeight

    onShownChanged: {
        if (shown) {
            visible = true
            presence.enter()
            return
        }
        presence.leave(() => {
            if (!appear.shown)
                appear.visible = false
        })
    }

    Presence {
        id: presence
        width: appear.width
        height: appear.height
    }
}
