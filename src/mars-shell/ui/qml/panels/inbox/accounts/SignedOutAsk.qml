pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: ask
    signal removeAsked(Item button)
    signal linkAgain()

    width: parent ? parent.width : implicitWidth
    spacing: Tokens.fieldGap
    bottomPadding: Tokens.askBelow

    Txt {
        width: parent.width
        role: "sub"
        wrapMode: Text.Wrap
        text: "Your phone no longer lists this computer. Link it again to get its chats back."
    }
    Row {
        anchors.right: parent.right
        spacing: Tokens.markGap
        Button { id: remove; kind: "plain"; text: "Remove…"; onClicked: ask.removeAsked(remove) }
        Button { kind: "primary"; text: "Link Again"; onClicked: ask.linkAgain() }
    }
}
