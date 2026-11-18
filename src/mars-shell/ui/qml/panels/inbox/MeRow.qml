pragma ComponentBehavior: Bound
import QtQuick

ListRow {
    id: meRow

    required property var row
    required property string service

    readonly property var me: meTopic.ready ? Object.assign({}, row, meTopic.data) : row
    readonly property string statusWords: [me.text ?? "", me.until_line ?? ""].filter(words => words !== "").join(" · ")
    readonly property string line: (me.text ?? "") !== "" ? statusWords : me.paused_line || "Set a status"

    padX: Tokens.chatRowPad

    Topic {
        id: meTopic
        name: meRow.service !== "" && meRow.visible && meRow.Window.window !== null && meRow.Window.window.visible ? `inbox.me/${meRow.service}` : ""
    }

    Avatar {
        id: face
        size: Tokens.meAvatar
        name: meRow.me.name || "You"
        picture: meRow.me.picture ?? ""
        mark: meRow.me.mark ?? ""
        markPops: true
    }
    Column {
        anchors.verticalCenter: face.verticalCenter
        x: face.width + Tokens.chatAvatarGap
        width: chevron.x - x - Tokens.chatTailGap
        NameLine {
            width: parent.width
            words.role: "name"
            text: meRow.me.name || "You"
            emoji: meRow.me.emoji ?? ""
            picture: meRow.me.emoji_file ?? ""
        }
        Txt {
            width: parent.width
            elide: Text.ElideRight
            role: (meRow.me.text ?? "") !== "" || (meRow.me.paused_line ?? "") !== "" ? "sub" : "caption"
            text: meRow.line
        }
    }
    RowMark {
        id: chevron
        anchors.right: parent.right
        anchors.verticalCenter: face.verticalCenter
        text: Tokens.glyphDown
    }
}
