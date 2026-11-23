pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: clashSide

    required property var file
    required property var picture
    required property string label
    readonly property real secondsToMs: 1000

    width: parent ? parent.width : implicitWidth
    spacing: Tokens.gap

    FilePicture {
        anchors.verticalCenter: parent.verticalCenter
        visible: clashSide.picture !== null
        size: Tokens.explorerComparePicture
        file: clashSide.picture ?? ({})
    }
    Column {
        width: clashSide.width - x
        anchors.verticalCenter: parent.verticalCenter
        Txt {
            width: parent.width
            role: "strong"
            elide: Text.ElideRight
            text: clashSide.label
        }
        Txt {
            width: parent.width
            role: "meta"
            visible: clashSide.file !== null
            text: clashSide.file ? Format.modified(clashSide.file.modified * clashSide.secondsToMs) : ""
        }
        Txt {
            width: parent.width
            role: "meta"
            visible: clashSide.file !== null && clashSide.file.kind !== "folder"
            text: clashSide.file ? Format.bytes(clashSide.file.size) : ""
        }
    }
}
