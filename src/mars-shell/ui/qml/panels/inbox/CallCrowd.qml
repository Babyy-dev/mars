pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: crowd
    required property var call
    required property real room
    readonly property var people: call.people ?? []
    readonly property real spotWidth: Tokens.callFace + Tokens.callFaceGap
    readonly property int fitting: Math.max(1, Math.floor(room / spotWidth))
    readonly property int shown: people.length <= fitting ? people.length : fitting - 1

    function firstName(name: string): string {
        const first = name.split(/\s+/)[0]
        const initial = Array.from(first)[0] ?? ""
        return initial.toUpperCase() !== initial.toLowerCase() ? first : name
    }

    Repeater {
        model: crowd.people.slice(0, crowd.shown)
        Column {
            id: spot
            required property var modelData
            readonly property string name: modelData[1] ?? ""
            readonly property bool connected: modelData[2] === "connected"
            width: crowd.spotWidth
            spacing: Tokens.roundControlCaptionGap
            Item {
                anchors.horizontalCenter: parent.horizontalCenter
                width: Tokens.callFace
                height: Tokens.callFace
                Avatar {
                    size: Tokens.callFace
                    ink: "white"
                    opacity: spot.connected ? 1 : Tokens.statusMutedAlpha
                    name: spot.name
                    picture: spot.modelData[4] ?? ""
                }
                Badge {
                    visible: !!spot.modelData[3]
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    small: true
                    attention: true
                    glyph: Tokens.glyphHand
                }
            }
            StageLabel {
                anchors.horizontalCenter: parent.horizontalCenter
                width: parent.width - Tokens.controlGap
                horizontalAlignment: Text.AlignHCenter
                role: "caption"
                quiet: !spot.connected
                text: crowd.firstName(spot.name)
            }
            HoverHandler {
                onHoveredChanged: hovered ? Tip.hover(spot, `${spot.name} · ${spot.connected ? "in the call" : (spot.modelData[2] || "invited")}${spot.modelData[3] ? " · hand raised" : ""}`) : Tip.leave(spot)
            }
        }
    }
    Item {
        visible: crowd.people.length > crowd.shown
        width: crowd.spotWidth
        height: Tokens.callFace
        StageLabel {
            anchors.centerIn: parent
            role: "sub"
            quiet: true
            text: `+${crowd.people.length - crowd.shown}`
        }
    }
}
