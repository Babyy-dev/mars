pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Calendar calendar
    name: "calendars"
    title: "Calendars"

    readonly property alias adder: adder

    Topic { id: list; name: page.calendar.isOpen ? "calendar.list" : "" }

    Column {
        width: parent.width
        Group {
            width: parent.width
            visible: list.list.length > 0
            Repeater {
                model: list.rows
                SettingsRow {
                    id: calRow
                    required property var row
                    objectName: "calendar.cal." + row.id
                    size: "tall"
                    title: row.name
                    sub: page.calendar.armedCalendar === row.id ? "Click × again to remove" : (row.where ?? "")
                    mark: Theme.role(row.color)
                    markShape: "dot"
                    pending: page.calendar.armedCalendar === row.id
                    trail: Component {
                        Button { objectName: "calendar.remove." + calRow.row.id; kind: "icon"; glyph: "\u{F0156}"; onClicked: page.calendar.removeCalendar(calRow.row.id) }
                    }
                }
            }
        }
        Item {
            width: parent.width
            height: 14 + adder.implicitHeight
            Field {
                id: adder
                objectName: "calendar.adder"
                y: 14
                width: parent.width - x - addButton.width - 8 - (page.calendar.adding ? 14 + 10 : 0)
                kind: "field"
                placeholder: "Paste a calendar link"
                onAccepted: page.calendar.addCalendar()
                onEdited: page.calendar.addError = ""
            }
            Spinner {
                visible: page.calendar.adding
                spinning: page.calendar.adding
                x: adder.x + adder.width + 10
                anchors.verticalCenter: adder.verticalCenter
            }
            Button {
                id: addButton
                objectName: "calendar.add"
                kind: "primary"
                text: "Add"
                x: parent.width - width
                anchors.verticalCenter: adder.verticalCenter
                enabled: page.calendar.linkOf(adder.text) !== "" && !page.calendar.adding
                onClicked: page.calendar.addCalendar()
            }
        }
        Txt {
            visible: page.calendar.addError !== ""
            x: 10
            width: parent.width - 20
            topPadding: 6
            wrapMode: Text.Wrap
            role: "error"
            text: page.calendar.addError
        }
        Item { width: 1; height: 14 }
        Group {
            width: parent.width
            SettingsRow {
                objectName: "calendar.google"
                size: "tall"
                title: "Get the link from Google"
                lead: "\u{F02AD}"
                leadClass: "badge"
                sub: "Secret address in iCal format"
                clickable: true
                trail: Component { Txt { role: "minor"; font.family: Tokens.fontGlyph; text: Tokens.glyphOutward } }
                onClicked: page.calendar.getLink()
            }
        }
    }
}
