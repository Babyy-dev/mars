pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: stacked

    property string glyph
    property string behind
    property int glyphSize: Tokens.glyph
    property color color: Theme.fg
    readonly property bool paired: behind !== ""
    readonly property real frontSize: paired ? Math.round(glyphSize * Tokens.stackedFront) : glyphSize
    readonly property real inkWidthShare: 14 / 24
    readonly property real inkHeightShare: 22 / 24
    readonly property real cutX: Math.floor(front.x + frontSize * (1 - inkWidthShare) / 2 - Tokens.stackedGap)
    readonly property real cutY: Math.floor(front.y + frontSize * (1 - inkHeightShare) / 2 - Tokens.stackedGap)

    implicitWidth: glyphSize
    implicitHeight: glyphSize

    Item {
        visible: stacked.paired
        width: stacked.cutX
        height: stacked.height
        clip: true
        Glyph {
            width: stacked.width
            height: stacked.height
            text: stacked.behind
            font.pixelSize: stacked.glyphSize
            color: stacked.color
        }
    }
    Item {
        visible: stacked.paired
        x: stacked.cutX
        width: stacked.width - x
        height: stacked.cutY
        clip: true
        Glyph {
            x: -stacked.cutX
            width: stacked.width
            height: stacked.height
            text: stacked.behind
            font.pixelSize: stacked.glyphSize
            color: stacked.color
        }
    }
    Glyph {
        id: front
        x: stacked.width - width
        y: stacked.height - height
        width: stacked.paired ? stacked.frontSize : stacked.width
        height: stacked.paired ? stacked.frontSize : stacked.height
        text: stacked.glyph
        font.pixelSize: stacked.frontSize
        color: stacked.color
    }
}
