pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var users: usersTopic.data
    readonly property bool known: users.me !== undefined
    readonly property var me: users.me ?? null
    readonly property var others: users.others ?? []
    readonly property bool amAdmin: me?.admin ?? false
    property int pictureRound: 0
    readonly property string myPicture: !me || me.picture === "" ? "" : pictureRound > 0 ? `${me.picture}?${pictureRound}` : me.picture

    function nameOf(person: var): string {
        return person.full_name || person.name
    }
    function kindOf(person: var): string {
        return person.admin ? `${person.name} · Administrator` : person.name
    }
    function choosePicture(): void {
        pictureChoice.run("", done => page.run("users.set_picture", {}, (ok, reply) => {
            done(ok, reply)
            if (ok && reply.path)
                page.pictureRound += 1
        }))
    }
    function rename(text: string): var {
        run("users.set_name", { name: text.trim() }, (ok, reply) => nameEdit.resolve(ok ? "" : Format.failure(reply)))
        return null
    }
    function remove(person: var): void {
        const name = nameOf(person)
        removing.askBeforeDestroying(`Remove ${name}?`, `${name} can’t sign in any more. Their home folder and files stay on this computer.`, "Remove", () => page.run("users.remove", { uid: person.uid }, null))
    }

    Topic { id: usersTopic; name: "users/all" }
    InFlight { id: pictureChoice }
    RowAccordion {
        id: accordion
        box: page.scroller
    }
    InlineEdit {
        id: nameEdit
        row: nameRow
        commit: text => page.rename(text)
    }
    aside: [
        ConfirmDialog { id: removing },
        ChangePasswordDialog { id: passwordDialog },
        AddAccountDialog { id: addDialog }
    ]

    component PersonRow: SettingsRow {
        id: personRow
        required property var modelData
        readonly property string key: String(modelData.uid)
        objectName: "users.person." + modelData.name
        size: "tall"
        lead: Tokens.glyphContact
        leadPicture: modelData.picture
        title: page.nameOf(modelData)
        sub: page.kindOf(modelData)
        clickable: true
        expanded: accordion.opened === key
        onClicked: accordion.toggle(personRow, key)
        detail: Component {
            SettingsRow {
                nested: true
                title: "Administrator"
                sub: page.amAdmin ? "Can add people and change the whole system" : "Only an administrator can change this"
                trail: Component {
                    Switch {
                        enabled: page.amAdmin
                        checked: personRow.modelData.admin
                        act: (on, done) => page.run("users.set_admin", { uid: personRow.modelData.uid, on: on }, done)
                    }
                }
            }
        }
        trail: Component {
            Button {
                text: "Remove…"
                filled: true
                enabled: page.amAdmin
                onClicked: page.remove(personRow.modelData)
            }
        }
    }

    listShown: page.known

    EmptyState {
        visible: page.known && page.me === null
        glyph: Tokens.glyphAccounts
        text: "The accounts service isn’t running, so accounts can’t be shown."
    }
    Header { text: "You"; first: true; visible: page.me !== null }
    SettingsGroup {
        visible: page.me !== null
        SettingsRow {
            objectName: "users.me"
            size: "tall"
            lead: Tokens.glyphContact
            leadPicture: page.myPicture
            title: page.me ? page.nameOf(page.me) : ""
            sub: page.me ? page.kindOf(page.me) : ""
            trail: Component {
                Button {
                    text: "Change picture…"
                    filled: true
                    enabled: !pictureChoice.running
                    onClicked: page.choosePicture()
                }
            }
        }
        SettingsRow {
            id: nameRow
            objectName: "users.fullName"
            title: "Full name"
            value: page.me?.full_name ?? ""
            clickable: true
            onClicked: nameEdit.begin(page.me?.full_name ?? "")
        }
        SettingsRow {
            objectName: "users.password"
            title: "Change password…"
            clickable: true
            onClicked: passwordDialog.ask()
        }
    }
    Header { text: "Other people"; visible: page.me !== null }
    SettingsGroup {
        visible: page.me !== null
        Repeater {
            model: page.others
            PersonRow {}
        }
        SettingsRow {
            objectName: "users.add"
            lead: Tokens.glyphAddPerson
            title: "Add someone…"
            sub: page.amAdmin ? "" : "Only an administrator can add or remove people"
            titleColor: Theme.accent
            enabled: page.amAdmin
            clickable: true
            onClicked: addDialog.ask()
        }
    }
}
