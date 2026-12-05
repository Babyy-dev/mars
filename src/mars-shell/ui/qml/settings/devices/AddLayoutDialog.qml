pragma ComponentBehavior: Bound
import QtQuick

WindowDialog {
    id: dialog

    required property var taken
    required property var run
    property var catalog: []
    property string failure
    readonly property string query: search.text.trim().toLowerCase()
    readonly property var offered: catalog.filter(entry => !dialog.isTaken(entry) && dialog.matches(entry))
    signal picked(var layout)

    function isTaken(entry: var): bool {
        return taken.some(layout => layout.layout === entry.layout && layout.variant === entry.variant)
    }
    function matches(entry: var): bool {
        return query === "" || entry.name.toLowerCase().includes(query) || entry.layout === query
    }
    function begin(): void {
        search.clear()
        failure = ""
        open()
        if (catalog.length > 0)
            return
        dialog.run("input.layouts", {}, (ok, reply) => {
            if (ok)
                dialog.catalog = reply.layouts ?? []
            else
                dialog.failure = Format.failure(reply)
        })
    }
    function choose(entry: var): void {
        close()
        picked({ layout: entry.layout, variant: entry.variant })
    }

    title: "Add a layout"
    firstFocus: search
    buttons: Button {
        text: "Cancel"
        onClicked: dialog.dismiss()
    }

    Field {
        id: search
        width: parent.width
        kind: "search"
        placeholder: "Search languages and layouts"
        onAccepted: {
            if (dialog.offered.length > 0)
                dialog.choose(dialog.offered[0])
        }
    }
    ScrollList {
        id: offeredList
        width: parent.width
        height: Tokens.layoutPickListHeight
        model: dialog.offered
        delegate: PickRow {
            id: layoutRow
            required property var modelData
            width: offeredList.width - offeredList.indicatorRoom
            glyphLead: true
            lead: ({ glyph: Tokens.glyphKeyboard })
            title: layoutRow.modelData.name
            sub: layoutRow.modelData.variant !== "" ? `${layoutRow.modelData.layout} · ${layoutRow.modelData.variant}` : layoutRow.modelData.layout
            onClicked: dialog.choose(layoutRow.modelData)
        }
    }
    Txt {
        width: parent.width
        visible: (dialog.catalog.length > 0 && dialog.offered.length === 0) || dialog.failure !== ""
        role: "meta"
        wrapMode: Text.Wrap
        text: dialog.failure !== "" ? dialog.failure : "No layouts match"
    }
}
