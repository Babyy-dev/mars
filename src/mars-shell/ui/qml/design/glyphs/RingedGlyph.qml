pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: ringed

    property string glyph
    property string behind
    property int glyphSize: Tokens.barText
    property color color: Theme.fg
    property real progress: -1
    property bool finished: false

    implicitWidth: Tokens.barRingSize
    implicitHeight: Tokens.barRingSize

    Spring { id: room; feel: Feels.glide; target: ring.carrying ? Tokens.ringedShrink : 1 }

    StackedGlyph {
        anchors.centerIn: parent
        glyph: ringed.glyph
        behind: ringed.behind
        glyphSize: ringed.glyphSize
        color: ringed.color
        scale: room.value
    }

    ProgressRing {
        id: ring
        anchors.fill: parent
        progress: ringed.progress
        finished: ringed.finished
    }
}
