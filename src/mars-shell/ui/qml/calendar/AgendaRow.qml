pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: ar
    required property var calendar
    required property var item
    readonly property bool isEvent: item.kind === "event"
    objectName: "calendar.row." + item.key
    size: "tall"
    title: item.title
    sub: item.sub
    subNum: true
    lead: isEvent ? "" : item.glyph
    leadClass: isEvent ? "" : "badge"
    mark: isEvent ? Theme.role(item.color) : "transparent"
    faded: isEvent && item.past
    trail: isEvent ? (item.join === "hidden" ? null : item.join === "primary" ? joinPrimary : joinPill) : cancel
    Component {
        id: joinPill
        PillButton { objectName: "calendar.join"; text: "Join"; onClicked: ar.calendar.join(ar.item) }
    }
    Component {
        id: joinPrimary
        Button { objectName: "calendar.join"; kind: "primary"; text: "Join"; onClicked: ar.calendar.join(ar.item) }
    }
    Component {
        id: cancel
        Button {
            id: cancelButton
            objectName: "calendar.cancel." + ar.item.key
            kind: "icon"
            glyph: Tokens.glyphClose
            onClicked: ar.calendar.cancelTimer(cancelButton, ar.item.key, ar.item.title)
        }
    }
}
