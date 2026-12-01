pragma ComponentBehavior: Bound
import QtQuick

ListRow {
    id: word

    property string title
    property string sub
    property string caption
    readonly property real captionShare: 0.4

    padX: Tokens.gap

    Item {
        width: parent.width
        height: Math.max(titleText.implicitHeight, subText.implicitHeight)

        Txt {
            id: titleText
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, parent.width - (captionText.visible ? captionText.width + Tokens.gap : 0))
            role: "strong"
            elide: Text.ElideRight
            maximumLineCount: 1
            text: word.title
        }
        Txt {
            id: subText
            anchors.verticalCenter: parent.verticalCenter
            x: titleText.width + Tokens.gap
            width: Math.max(0, (captionText.visible ? captionText.x - Tokens.gap : parent.width) - x)
            role: "sub"
            elide: Text.ElideRight
            maximumLineCount: 1
            text: word.sub
        }
        Txt {
            id: captionText
            visible: word.caption !== ""
            anchors.verticalCenter: parent.verticalCenter
            x: parent.width - width
            width: Math.min(implicitWidth, parent.width * word.captionShare)
            role: "caption"
            elide: Text.ElideRight
            maximumLineCount: 1
            text: word.caption
        }
    }
}
