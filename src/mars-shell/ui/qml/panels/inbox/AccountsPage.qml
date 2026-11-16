pragma ComponentBehavior: Bound
import QtQuick

ScrollBox {
    id: page
    property bool shown: false
    readonly property var accounts: accountsTopic.data
    readonly property bool installed: accounts.installed !== false
    readonly property var connectedNames: accountRows.filter(account => account.ask === "" && account.state === "connected").map(account => account.name)
    readonly property var accountRows: accounts.accounts ?? []
    readonly property var addable: accounts.addable ?? []
    property var linking: []
    readonly property bool accountsTopicReady: accountsTopic.ready
    signal linked()

    function command(verb: string, args: var): void { Core.call(verb, args, Core.logged(`inbox: ${verb}`)) }
    function followLinking(): void {
        if (linking.some(name => page.connectedNames.indexOf(name) >= 0))
            linked()
        linking = accountRows.filter(account => account.ask === "scan" || account.ask === "password").map(account => account.name)
    }
    onAccountRowsChanged: followLinking()
    onShownChanged: if (shown) linking = []

    maxHeight: height

    Topic { id: accountsTopic; name: page.shown ? "inbox.accounts" : "" }
    Menu { id: menu }

    Column {
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(Tokens.accountsWidth, page.width)
        topPadding: Tokens.accountsAbove
        bottomPadding: Tokens.accountsBelow

        Txt { x: Tokens.pad; role: "display"; text: "Accounts" }
        Txt {
            x: Tokens.pad
            width: parent.width - 2 * Tokens.pad
            topPadding: Tokens.heroAbove
            bottomPadding: Tokens.accountsIntroBelow
            role: "sub"
            wrapMode: Text.Wrap
            text: page.installed ? "Each one is linked to its app on your phone, and its chats come here."
                                 : "Its accounts can be added once it's ready."
        }
        Group {
            width: parent.width
            visible: !page.installed
            SettingsRow {
                size: "tall"
                lead: Tokens.glyphInbox
                title: "Building the inbox"
                sub: "The first build takes a few minutes after setup. Open this again then."
            }
        }
        Header { first: true; visible: page.installed && page.accountRows.length > 0; text: "Your Accounts" }
        Group {
            width: parent.width
            visible: page.installed && page.accountRows.length > 0
            Repeater {
                model: page.accountRows
                AccountRow {
                    required property var modelData
                    account: modelData
                    onRemoveAsked: (row, account) => menu.under(row, [["Remove", () => page.command("inbox.account_remove", { name: account.name }), "danger"]],
                                                                `Remove ${account.name}? The phone unlinks this computer`)
                    onCancelled: account => page.command("inbox.account_remove", { name: account.name })
                    onAddAsked: account => page.command("inbox.account_add", { unit: account.unit })
                }
            }
        }
        Header { first: page.accountRows.length === 0; visible: page.installed && page.addable.length > 0; text: "Add an Account" }
        Group {
            width: parent.width
            visible: page.installed && page.addable.length > 0
            Repeater {
                model: page.addable
                SettingsRow {
                    id: addRow
                    required property var modelData
                    objectName: "inbox.add." + modelData.unit
                    size: "tall"
                    lead: modelData.glyph ?? ""
                    leadClass: "badge"
                    leadTint: modelData.tint ?? ""
                    title: modelData.name ?? ""
                    sub: modelData.sub ?? ""
                    subError: !!modelData.error
                    subLead: modelData.adding ? spinner : null
                    clickable: !modelData.adding
                    extra: modelData.adding ? null : addWord
                    onClicked: page.command("inbox.account_add", { unit: addRow.modelData.unit })
                    Component { id: spinner; Spinner { spinning: true } }
                    Component { id: addWord; Txt { role: "strong"; color: Theme.accent; text: "Add" } }
                }
            }
        }
        Footer {
            visible: page.installed && page.accountsTopicReady && page.addable.length === 0
            text: "Every app the inbox works with is added."
        }
    }
}
