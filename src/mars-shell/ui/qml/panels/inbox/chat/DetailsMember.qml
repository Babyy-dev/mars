pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property var member
    required property ThreadDetails details
    required property Menu menu
    property bool admin: false

    readonly property string name: member.name ?? ""

    function choices(): var {
        const list = [[`Message ${name}`, () => details.chatView.openChat(member.id)]]
        if (!admin)
            return list
        list.push(null)
        if (member.role === "member")
            list.push(["Make an admin", () => details.change("change_member", { member: member.id, to: "admin" })])
        else if (member.role === "admin")
            list.push(["Dismiss as admin", () => details.change("change_member", { member: member.id, to: "member" })])
        list.push([`Remove ${name}…`, [`Remove ${name} from the group?`,
                   [["Remove", () => details.change("change_member", { member: member.id, to: "remove" }), "danger"]]], "danger"])
        return list
    }

    title: name
    value: member.role_name ?? ""
    size: "tall"
    indent: true
    clickable: !member.you
    onClicked: menu.under(row, choices(), "")
    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        enabled: !row.member.you
        acceptedButtons: Qt.RightButton
        onTapped: (point, button) => row.menu.popup(row, point.position.x, point.position.y, row.choices(), "")
    }
}
