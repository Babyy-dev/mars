pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: hints

    property string count
    readonly property string keys: "↵ paste   ⇧↵ copy   del remove   esc close"
    readonly property int lineHeight: 22

    width: parent ? parent.width : implicitWidth
    height: lineHeight

    Txt {
        x: Tokens.rowPad
        width: tally.x - x
        height: hints.height
        role: "caption"
        elide: Text.ElideRight
        text: hints.keys
    }
    Txt {
        id: tally
        x: hints.width - Tokens.rowPad - width
        height: hints.height
        role: "caption"
        num: true
        text: hints.count
    }
}
