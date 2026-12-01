pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: scrim
    property bool fromBottom: false
    property real strength: 0.55
    gradient: Gradient {
        GradientStop { position: 0; color: Qt.rgba(0, 0, 0, scrim.fromBottom ? 0 : scrim.strength) }
        GradientStop { position: 1; color: Qt.rgba(0, 0, 0, scrim.fromBottom ? scrim.strength : 0) }
    }
}
