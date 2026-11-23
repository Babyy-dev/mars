pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: scrim
    property bool fromBottom: false
    property real strength: 0.55
    radius: Tokens.inner
    gradient: Gradient {
        GradientStop { position: 0; color: Qt.rgba(0, 0, 0, scrim.fromBottom ? 0 : scrim.strength) }
        GradientStop { position: 1; color: Qt.rgba(0, 0, 0, scrim.fromBottom ? scrim.strength : 0) }
    }
}
