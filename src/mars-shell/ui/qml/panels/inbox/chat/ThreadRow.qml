pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: line

    required property var row
    required property string rowId
    required property int index
    required property ChatView chatView
    property string lit
    property bool arriving: false

    Component.onCompleted: arriving = chatView.arrivalsShown && index === ListView.view.count - 1

    readonly property string type: row.type ?? ""
    readonly property bool notice: type === "msg" && row.kind === "notice"

    implicitHeight: arrive.implicitHeight
    height: implicitHeight

    Arrive {
        id: arrive
        width: line.width
        arrived: !line.arriving
        end: !!line.row.me
        Loader {
            width: line.width
            sourceComponent: line.type === "msg" && !line.notice ? message
                       : line.type === "typing" ? typing
                       : marker
        }
    }

    Component {
        id: marker
        ThreadLine {
            width: line.width
            kind: line.notice ? "notice" : line.type
            text: line.row.text ?? ""
            maxWidth: line.chatView.wordsWidth
        }
    }
    Component {
        id: typing
        TypingRow {}
    }
    Component {
        id: message
        MessageRow {
            width: line.width
            message: line.row
            chatView: line.chatView
            lit: line.lit === line.rowId
        }
    }
}
