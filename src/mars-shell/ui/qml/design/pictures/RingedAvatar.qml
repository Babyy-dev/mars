pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: ringed
    property string name
    property string picture
    property int size: 36
    property string ring: ""
    property bool adding: false
    readonly property int ringWidth: 2
    readonly property int ringGap: 2
    readonly property real seenAlpha: 0.25
    readonly property int edge: ringWidth + ringGap

    implicitWidth: size + 2 * edge
    implicitHeight: size + 2 * edge

    RoundedBox {
        anchors.fill: parent
        radius: width / 2
        color: "transparent"
        border.width: ringed.ringWidth
        border.color: ringed.ring === "unseen" ? Theme.accent : ringed.ring === "seen" ? Theme.alpha(Theme.fg, ringed.seenAlpha) : "transparent"
    }
    Avatar {
        x: ringed.edge
        y: ringed.edge
        size: ringed.size
        name: ringed.name
        picture: ringed.picture
    }
    Badge {
        visible: ringed.adding
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        small: true
        tone: "on"
        glyph: Tokens.glyphPlus
    }
}
