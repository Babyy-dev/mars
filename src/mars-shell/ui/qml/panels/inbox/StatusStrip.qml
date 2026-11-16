pragma ComponentBehavior: Bound
import QtQuick

Flickable {
    id: strip
    required property var people
    readonly property bool posted: people.some(person => person.me)
    readonly property int firstMuted: people.findIndex(person => person.muted)
    signal opened(var person)
    signal postAsked()

    height: visible ? faces.implicitHeight : 0
    contentWidth: faces.implicitWidth
    flickableDirection: Flickable.HorizontalFlick
    boundsBehavior: Flickable.StopAtBounds
    clip: true

    WheelHandler {
        orientation: Qt.Vertical
        onWheel: event => strip.contentX = Math.max(0, Math.min(strip.contentWidth - strip.width, strip.contentX - event.angleDelta.y / Tokens.wheelNotch * Tokens.stripWheelStep))
    }

    Row {
        id: faces
        spacing: Tokens.statusFaceGap
        StatusFace {
            visible: !strip.posted
            person: ({ me: true, name: "You", tooltip: "Post a Status" })
            adding: true
            onClicked: strip.postAsked()
        }
        Repeater {
            model: strip.people
            Row {
                id: entry
                required property var modelData
                required property int index
                spacing: Tokens.statusFaceGap
                Hairline {
                    visible: entry.index === strip.firstMuted
                    vertical: true
                    anchors.verticalCenter: parent.verticalCenter
                    height: Tokens.statusFace / 2
                }
                StatusFace {
                    person: entry.modelData
                    onClicked: strip.opened(entry.modelData)
                }
            }
        }
    }
}
