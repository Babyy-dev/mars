pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: fade
    required property bool current
    opacity: alpha.value
    visible: opacity > 0
    enabled: current

    Spring {
        id: alpha
        feel: Feels.fade
        target: fade.current ? 1 : 0
    }
}
