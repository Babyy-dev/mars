pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: pair

    property string name
    property string value

    implicitHeight: Math.max(nameText.implicitHeight, valueText.implicitHeight)

    Txt {
        id: nameText
        role: "sub"
        text: pair.name
    }
    Txt {
        id: valueText
        anchors.right: parent.right
        width: Math.min(implicitWidth, pair.width - nameText.implicitWidth - Tokens.gap)
        horizontalAlignment: Text.AlignRight
        elide: Text.ElideRight
        role: "meta"
        color: Theme.fg
        num: true
        text: pair.value
    }
}
