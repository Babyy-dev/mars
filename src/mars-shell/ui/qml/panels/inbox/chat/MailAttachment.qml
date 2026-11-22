pragma ComponentBehavior: Bound
import QtQuick

InsetCard {
    id: chip

    required property var attachment
    required property var message
    required property ChatView chatView
    property bool fetching: false

    readonly property string name: attachment.name ?? ""

    clickable: !fetching
    tip: `Open ${name}`
    implicitHeight: row.implicitHeight + 2 * pad
    onClicked: {
        fetching = true
        chatView.openAttachment(message, attachment.index ?? 0, () => chip.fetching = false)
    }

    Pending { id: waiting; active: chip.fetching }

    Row {
        id: row
        width: parent.width
        spacing: Tokens.pad
        Item {
            anchors.verticalCenter: parent.verticalCenter
            width: kind.implicitWidth
            height: kind.implicitHeight
            Glyph {
                id: kind
                opacity: waiting.shown ? 0 : 1
                text: chip.attachment.glyph ?? ""
                font.pixelSize: Tokens.messageDocGlyph
            }
            Spinner {
                anchors.centerIn: parent
                spinning: waiting.shown
            }
        }
        Column {
            anchors.verticalCenter: parent.verticalCenter
            width: row.width - x
            Txt {
                width: parent.width
                text: chip.name
                elide: Text.ElideMiddle
            }
            Txt {
                width: parent.width
                visible: text !== ""
                role: "caption"
                text: chip.attachment.size > 0 ? Format.bytes(chip.attachment.size) : ""
            }
        }
    }
}
