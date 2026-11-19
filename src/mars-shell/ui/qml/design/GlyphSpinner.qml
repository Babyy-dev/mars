pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: spinner

    property var frames: []
    property int frameMs: 120
    property bool spinning: false
    property int start: 0
    property int size: 21
    property color color: Theme.alpha(Theme.fg, 0.55)
    property int index: start
    readonly property bool mapped: visible && Window.window !== null && Window.window.visible

    implicitWidth: size
    implicitHeight: size

    Timer {
        interval: spinner.frameMs
        repeat: true
        running: spinner.spinning && spinner.mapped && spinner.frames.length > 1
        onTriggered: spinner.index = (spinner.index + 1) % spinner.frames.length
    }

    Text {
        id: frameText
        visible: spinner.spinning && spinner.frames.length > 0
        text: spinner.frames.length ? spinner.frames[spinner.index % spinner.frames.length] : ""
        color: spinner.color
        font.family: Tokens.fontGlyph
        font.pixelSize: spinner.size
        renderType: Text.NativeRendering
        TextMetrics { id: ink; font: frameText.font; text: frameText.text }
        x: (spinner.width - ink.tightBoundingRect.width) / 2 - ink.tightBoundingRect.x
        y: (spinner.height - ink.tightBoundingRect.height) / 2 - ink.tightBoundingRect.y - frameText.baselineOffset
    }
}
