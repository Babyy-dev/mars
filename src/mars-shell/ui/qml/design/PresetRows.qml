pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: rows

    required property string prefix
    required property var run
    required property Menu menu
    property var names: []
    property string chosen: ""
    property bool own: false
    readonly property bool editing: saveRow.editing
    signal failed(string why)

    width: parent ? parent.width : 0

    function failure(reply: var): string {
        return reply.msg ?? reply.code ?? ""
    }
    function pick(name: string, then: var): void {
        run(`${prefix}.preset`, { name: name }, then)
    }
    function arrange(from: int, to: int): void {
        const order = names.slice()
        const moved = order.splice(from, 1)[0]
        order.splice(to, 0, moved)
        const args = { preset: moved }
        if (to + 1 < order.length)
            args.before = order[to + 1]
        run(`${prefix}.arrange`, args, null)
    }
    function forget(item: Item): void {
        const name = chosen
        menu.confirm(item, "Forget", `Forget “${name}”?`, () => rows.run(`${rows.prefix}.forget`, { name: name }, null))
    }

    InlineEdit {
        id: nameEdit
        row: saveRow
        commit: text => {
            const name = text.trim()
            if (name === "")
                return "Give it a name."
            rows.run(`${rows.prefix}.save`, { name: name }, (ok, reply) => nameEdit.resolve(ok ? "" : rows.failure(reply)))
            return null
        }
        onFailed: why => rows.failed(why)
    }

    SettingsRow {
        id: saveRow
        objectName: "preset.save"
        title: "Save as Preset…"
        titleColor: Theme.accent
        clickable: !editing
        onClicked: nameEdit.begin("")
    }
    SettingsRow {
        id: forgetRow
        objectName: "preset.forget"
        visible: rows.own
        title: `Forget “${rows.chosen}”`
        destructive: true
        clickable: true
        onClicked: rows.forget(forgetRow)
    }
}
