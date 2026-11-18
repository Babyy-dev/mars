pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: body

    required property ThreadDetails details
    required property Menu menu
    readonly property var info: details.known
    readonly property bool group: !!info.group

    spacing: Tokens.messageGap
    bottomPadding: Tokens.cardPad

    Column {
        width: body.width
        topPadding: Tokens.messageGap
        bottomPadding: Tokens.pad
        Avatar {
            anchors.horizontalCenter: parent.horizontalCenter
            size: Tokens.detailsFace
            name: body.info.name ?? ""
            picture: body.info.picture ?? ""
        }
        Txt {
            width: parent.width
            topPadding: Tokens.pad
            role: "headline"
            text: body.info.name ?? ""
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
            maximumLineCount: Tokens.historyLines
        }
        Txt {
            visible: text !== ""
            width: parent.width
            role: "sub"
            num: true
            text: body.info.sub ?? ""
            horizontalAlignment: Text.AlignHCenter
        }
    }
    Txt {
        visible: body.details.loading || body.details.failed !== ""
        width: body.width
        role: "sub"
        text: body.details.failed !== "" ? body.details.failed : "Asking WhatsApp…"
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
    }
    Header {
        visible: (body.info.about ?? "") !== ""
        first: true
        text: body.group ? "Description" : "About"
    }
    Group {
        visible: (body.info.about ?? "") !== ""
        width: body.width
        Txt {
            width: parent.width
            padding: Tokens.pad
            text: body.info.about ?? ""
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }
    }
    Txt {
        visible: text !== ""
        width: body.width
        role: "sub"
        text: body.info.made ?? ""
        wrapMode: Text.Wrap
    }
    Group {
        width: body.width
        SettingsRow {
            id: timer
            title: "Disappearing messages"
            lead: "\u{F13AB}"
            value: body.info.expiration_name ?? ""
            clickable: true
            onClicked: body.menu.under(timer, (body.info.lengths ?? []).map(length => [
                length.name, () => body.details.change("set_expiration", { length: length.id }),
                ...(length.current ? ["current"] : [])]), "")
        }
        SettingsRow {
            visible: body.group && !body.details.loading && !!body.info.can_invite
            title: "Invite link"
            lead: "\u{F0337}"
            sub: body.details.linkSaid
            indent: true
            clickable: true
            onClicked: body.details.copyLink()
        }
    }
    Header {
        visible: body.group && (body.info.members ?? []).length > 0
        text: "Members"
    }
    Group {
        visible: body.group && (body.info.members ?? []).length > 0
        width: body.width
        Repeater {
            model: body.info.members ?? []
            delegate: DetailsMember {
                required property var modelData
                member: modelData
                availability: body.details.memberMarks[modelData.id] ?? modelData
                details: body.details
                menu: body.menu
                admin: !!body.info.admin
            }
        }
    }
    Group {
        visible: !body.details.loading && body.details.failed === ""
        width: body.width
        SettingsRow {
            id: end
            readonly property string who: body.info.name || "them"
            title: body.group ? "Leave the group…" : body.info.blocked ? "Unblock" : "Block…"
            lead: body.group ? "\u{F0206}" : "\u{F00B2}"
            titleColor: body.info.blocked && !body.group ? Theme.fg : Theme.red
            clickable: true
            onClicked: {
                if (body.group)
                    body.menu.under(end, [["Leave", () => body.details.change("leave", {}), "danger"]], "Leave this group?")
                else if (body.info.blocked)
                    body.details.change("block", { blocked: false })
                else
                    body.menu.under(end, [["Block", () => body.details.change("block", { blocked: true }), "danger"]], `Block ${who}?`)
            }
        }
    }
}
