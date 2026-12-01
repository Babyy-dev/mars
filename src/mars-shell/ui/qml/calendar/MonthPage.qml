pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Calendar calendar
    name: "main"

    readonly property alias months: months

    Column {
        width: parent.width

        Item {
            width: parent.width
            height: 4 + Math.max(bigDay.implicitHeight, words.implicitHeight) + 10
            Txt {
                id: bigDay
                x: 8
                y: 4
                height: parent.height - 14
                role: "display"
                text: page.calendar.summary.hero ? page.calendar.summary.hero.day : ""
            }
            Column {
                id: words
                x: bigDay.x + bigDay.implicitWidth + 12
                anchors.verticalCenter: bigDay.verticalCenter
                Txt { role: "headline"; text: page.calendar.summary.hero ? page.calendar.summary.hero.weekday : "" }
                Txt { role: "sub"; text: page.calendar.summary.hero ? page.calendar.summary.hero.week : "" }
            }
            Button {
                objectName: "calendar.manage"
                kind: "icon"
                glyph: Tokens.glyphCalendar
                x: parent.width - 8 - width
                anchors.verticalCenter: bigDay.verticalCenter
                onClicked: page.calendar.openCalendars("")
            }
        }

        Item {
            readonly property bool hasNext: !!page.calendar.summary.next
            visible: hasNext
            width: parent.width
            height: hasNext ? nextGroup.implicitHeight + 4 : 0
            Group {
                id: nextGroup
                width: parent.width
                Repeater {
                    model: page.calendar.summary.next ? [page.calendar.summary.next] : []
                    AgendaRow { required property var modelData; item: modelData; calendar: page.calendar }
                }
            }
        }

        Header {
            above: Tokens.pad
            role: "title"
            text: page.calendar.month ? page.calendar.monthNames[page.calendar.month - 1] + (page.calendar.today !== "" && page.calendar.year !== Number(page.calendar.today.slice(0, 4)) ? " " + page.calendar.year : "") : ""
            trail: Component {
                Row {
                    spacing: 0
                    PillButton {
                        id: todayPill
                        objectName: "calendar.today"
                        anchors.verticalCenter: parent.verticalCenter
                        visible: page.calendar.today !== "" && (page.calendar.year !== Number(page.calendar.today.slice(0, 4)) || page.calendar.month !== Number(page.calendar.today.slice(5, 7)))
                        text: "Today"
                        onClicked: page.calendar.select(page.calendar.today, null)
                    }
                    Item { width: Tokens.relatedGap; height: 1; visible: todayPill.visible }
                    Button { objectName: "calendar.prev"; kind: "icon"; glyph: Tokens.glyphBack; anchors.verticalCenter: parent.verticalCenter; onClicked: page.calendar.stepMonth(-1) }
                    Button { objectName: "calendar.next"; kind: "icon"; glyph: Tokens.glyphNext; anchors.verticalCenter: parent.verticalCenter; onClicked: page.calendar.stepMonth(1) }
                }
            }
        }

        SlideStack {
            id: months
            width: parent.width
            page: Component {
                MonthGrid {
                    today: page.calendar.today
                    selected: page.calendar.selected
                    onPicked: day => page.calendar.select(day, null)
                }
            }
            WheelSteps {
                anchors.fill: parent
                onStepped: by => page.calendar.stepMonth(by)
            }
        }

        Column {
            id: agenda
            width: parent.width
            readonly property var items: page.calendar.eventRows.filter(r => r.day === page.calendar.selected)
            Header { above: 12; text: page.calendar.selected !== "" && page.calendar.today !== "" ? page.calendar.dayTitle(page.calendar.selected) : "" }
            ScrollBox {
                width: parent.width
                maxHeight: page.calendar.agendaMax
                Group {
                    width: parent.width
                    visible: agenda.items.length > 0
                    Repeater {
                        model: agenda.items
                        AgendaRow { required property var modelData; item: modelData; calendar: page.calendar }
                    }
                }
                EmptyState {
                    visible: agenda.items.length === 0
                    text: "No events"
                }
            }
        }
    }
}
