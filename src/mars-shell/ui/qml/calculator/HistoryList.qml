pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

Item {
    id: list

    required property History history
    property bool arrivalDue: false
    signal picked()

    implicitHeight: list.history.count > 0 ? lines.contentHeight : empty.implicitHeight

    Connections {
        target: list.history
        function onRecorded(): void { list.arrivalDue = true }
    }

    ScrollList {
        id: lines
        width: list.width
        height: list.height
        model: list.history
        delegate: HistoryRow {
            id: row
            required property int index
            width: lines.width - lines.indicatorRoom
            onPicked: withExpression => {
                list.history.pick(row.index, withExpression)
                list.picked()
            }
            Component.onCompleted: {
                if (!list.arrivalDue || row.index !== 0)
                    return
                row.arriving = true
                list.arrivalDue = false
            }
        }
    }

    Txt {
        id: empty
        visible: list.history.count === 0
        width: list.width
        horizontalAlignment: Text.AlignRight
        role: "empty"
        text: "No calculations yet"
    }
}
