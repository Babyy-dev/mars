pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: crowd
    required property var call
    readonly property var people: call.people ?? []

    spacing: Tokens.controlGap

    Repeater {
        model: crowd.people.slice(0, Tokens.callFaces)
        Item {
            id: spot
            required property var modelData
            readonly property bool connected: modelData[2] === "connected"
            width: Tokens.callFace
            height: Tokens.callFace
            Avatar {
                size: Tokens.callFace
                ink: "white"
                opacity: spot.connected ? 1 : Tokens.statusMutedAlpha
                name: spot.modelData[1] ?? ""
            }
            Badge {
                visible: !!spot.modelData[3]
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                small: true
                attention: true
                glyph: Tokens.glyphHand
            }
            HoverHandler {
                onHoveredChanged: hovered ? Tip.hover(spot, `${spot.modelData[1]} · ${spot.connected ? "in the call" : (spot.modelData[2] || "invited")}${spot.modelData[3] ? " · hand raised" : ""}`) : Tip.leave(spot)
            }
        }
    }
    StageLabel {
        visible: crowd.people.length > Tokens.callFaces
        anchors.verticalCenter: parent.verticalCenter
        role: "sub"
        quiet: true
        text: `+${crowd.people.length - Tokens.callFaces}`
    }
}
