pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: outline

    property var shape: null
    property string label
    readonly property real shorter: Math.min(width, height)
    readonly property real fallbackCorner: Math.max(Tokens.small, Math.round(shorter * Tokens.deviceCornerShare))
    readonly property var corners: shape && shape.corners ? shape.corners.map(share => share * shorter)
                                                           : [fallbackCorner, fallbackCorner, fallbackCorner, fallbackCorner]
    readonly property real corner: Math.max(...corners)
    readonly property var cutouts: shape ? shape.cutouts ?? [] : []
    readonly property var folds: shape ? shape.folds ?? [] : []

    Rectangle {
        anchors.fill: parent
        topLeftRadius: outline.corners[0]
        topRightRadius: outline.corners[1]
        bottomRightRadius: outline.corners[2]
        bottomLeftRadius: outline.corners[3]
        color: Theme.bgAlt
        border.width: Tokens.deviceEdge
        border.color: Theme.alpha(Theme.fg, Tokens.hairlineAlpha)
    }

    Repeater {
        model: outline.folds
        Rectangle {
            required property var modelData
            readonly property bool upright: modelData.line === "vertical"
            x: upright ? Math.round((modelData.x + modelData.w / 2) * outline.width - width / 2) : 0
            y: upright ? 0 : Math.round((modelData.y + modelData.h / 2) * outline.height - height / 2)
            width: upright ? Tokens.deviceEdge : outline.width
            height: upright ? outline.height : Tokens.deviceEdge
            color: Theme.alpha(Theme.fg, modelData.state === "half_opened" ? Tokens.foldBentAlpha : Tokens.hairlineAlpha)
        }
    }

    Repeater {
        model: outline.cutouts
        Rectangle {
            required property var modelData
            readonly property real centreX: (modelData.x + modelData.w / 2) * outline.width
            readonly property real centreY: (modelData.y + modelData.h / 2) * outline.height
            width: Math.max(Tokens.deviceHoleLeast, modelData.w * outline.width)
            height: Math.max(Tokens.deviceHoleLeast, modelData.h * outline.height)
            x: centreX - width / 2
            y: centreY - height / 2
            radius: Math.min(width, height) / 2
            color: Qt.rgba(0, 0, 0, Tokens.deviceHoleAlpha)
        }
    }

    Txt {
        visible: outline.label !== "" && outline.width >= Tokens.tileNameLeast
        x: Tokens.deviceLabelPad
        y: outline.height - height - Tokens.deviceLabelPad
        width: outline.width - 2 * Tokens.deviceLabelPad
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        role: "caption"
        font.weight: Font.Medium
        renderType: Text.QtRendering
        text: outline.label
    }
}
