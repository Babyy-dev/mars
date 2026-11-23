pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: gauge

    property real level: 0
    property string inside
    property string label
    property string main
    property string caption
    readonly property real hotAbove: 0.85

    implicitWidth: dial.width + Tokens.gap + words.implicitWidth
    implicitHeight: Math.max(dial.height, words.implicitHeight)

    FillRing {
        id: dial
        anchors.verticalCenter: parent.verticalCenter
        level: gauge.level
        hot: gauge.level > gauge.hotAbove
        text: gauge.inside
    }
    Column {
        id: words
        x: dial.width + Tokens.gap
        width: gauge.width - x
        anchors.verticalCenter: parent.verticalCenter
        Txt {
            width: parent.width
            role: "sub"
            elide: Text.ElideRight
            text: gauge.label
        }
        Txt {
            width: parent.width
            role: "title"
            num: true
            elide: Text.ElideRight
            text: gauge.main
        }
        Txt {
            width: parent.width
            visible: text !== ""
            role: "caption"
            num: true
            elide: Text.ElideRight
            text: gauge.caption
        }
    }
}
