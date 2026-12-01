pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: divider

    property real split: 0.5
    property string before
    property string after
    readonly property real keep: Tokens.compareKnob / 2 + Tokens.pictureLabelInset
    readonly property real splitX: Math.max(keep, Math.min(width - keep, split * width))

    function bounded(value: real): real {
        return width > 2 * keep ? Math.max(keep / width, Math.min(1 - keep / width, value)) : 0.5
    }

    activeFocusOnTab: true
    Keys.onLeftPressed: split = bounded(split - Tokens.strengthStep)
    Keys.onRightPressed: split = bounded(split + Tokens.strengthStep)

    PictureLabel {
        x: Tokens.pictureLabelInset
        y: divider.height - height - Tokens.pictureLabelInset
        text: divider.before
    }
    PictureLabel {
        x: divider.width - width - Tokens.pictureLabelInset
        y: divider.height - height - Tokens.pictureLabelInset
        text: divider.after
    }
    Rectangle {
        x: divider.splitX - width / 2
        width: Tokens.compareLine
        height: divider.height
        color: "white"
    }
    RoundedBox {
        id: knob
        x: divider.splitX - width / 2
        y: (divider.height - height) / 2
        width: Tokens.compareKnob
        height: width
        radius: width / 2
        color: "white"
        Shadow {
            card: knob
            radius: knob.radius
            layers: Tokens.shadowPacked
            room: Tokens.shadowPackedRoom
            z: -1
        }
        Glyph {
            anchors.centerIn: parent
            text: Tokens.glyphBack + Tokens.glyphNext
            font.pixelSize: Tokens.secondary
            color: "black"
        }
    }
    FocusRing {
        visible: divider.activeFocus
        around: knob
        cornerRadius: knob.radius
    }

    MouseArea {
        anchors.fill: parent
        preventStealing: true
        cursorShape: Qt.SizeHorCursor
        property real grab: 0
        function place(px: real): void {
            divider.split = divider.bounded((px - grab) / width)
        }
        onPressed: mouse => {
            grab = Math.abs(mouse.x - divider.splitX) <= Tokens.compareKnob / 2 ? mouse.x - divider.splitX : 0
            place(mouse.x)
            divider.forceActiveFocus()
        }
        onPositionChanged: mouse => place(mouse.x)
    }
}
