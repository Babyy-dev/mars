pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: option

    property string label
    default property alias content: holder.data

    implicitHeight: Math.max(name.implicitHeight, holder.height)

    Txt {
        id: name
        width: Tokens.explorerRenameLabel
        height: option.height
        role: "sub"
        elide: Text.ElideRight
        text: option.label
    }
    Item {
        id: holder
        x: Tokens.explorerRenameLabel
        width: option.width - x
        height: childrenRect.height
    }
}
