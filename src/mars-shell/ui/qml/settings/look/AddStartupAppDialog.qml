pragma ComponentBehavior: Bound
import QtQuick

WindowDialog {
    id: dialog

    property var catalog: []
    property bool fetched: false
    property bool sending: false
    property string failure
    readonly property string query: search.text.trim().toLowerCase()
    readonly property var offered: catalog.filter(app => dialog.matches(app))
    signal added()

    function matches(app: var): bool {
        return query === "" || app.name.toLowerCase().includes(query) || app.id.toLowerCase().includes(query)
    }
    function begin(): void {
        search.clear()
        failure = ""
        fetched = false
        catalog = []
        open()
        Core.call("startup.apps", {}, (ok, reply) => {
            dialog.fetched = true
            if (ok)
                dialog.catalog = reply.apps ?? []
            else
                dialog.failure = Format.failure(reply)
        })
    }
    function choose(app: var): void {
        if (sending)
            return
        sending = true
        failure = ""
        Core.call("startup.add", { app: app.id }, (ok, reply) => {
            dialog.sending = false
            if (ok) {
                dialog.close()
                dialog.added()
                return
            }
            dialog.failure = Format.failure(reply)
            dialog.shake()
        })
    }

    title: "Add an app"
    firstFocus: search
    buttons: Button {
        text: "Cancel"
        onClicked: dialog.dismiss()
    }

    Field {
        id: search
        width: parent.width
        kind: "search"
        placeholder: "Search apps"
        enabled: !dialog.sending
        onAccepted: {
            if (dialog.offered.length > 0)
                dialog.choose(dialog.offered[0])
        }
    }
    ScrollList {
        id: offeredList
        width: parent.width
        height: Tokens.pickListHeight
        model: dialog.offered
        delegate: PickRow {
            id: appRow
            required property var modelData
            width: offeredList.width - offeredList.indicatorRoom
            enabled: !dialog.sending
            lead: appRow.modelData.icon ? ({ icons: [appRow.modelData.icon] }) : ({ glyph: Tokens.glyphApps })
            title: appRow.modelData.name
            onClicked: dialog.choose(appRow.modelData)
        }
    }
    Txt {
        width: parent.width
        visible: (dialog.fetched && dialog.offered.length === 0) || dialog.failure !== ""
        role: "meta"
        wrapMode: Text.Wrap
        text: dialog.failure !== "" ? dialog.failure : dialog.catalog.length === 0 ? "No more apps to add" : "No apps match"
    }
}
