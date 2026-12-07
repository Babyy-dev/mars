pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: printRow

    required property FingerprintPage owner
    required property string key
    readonly property var saved: owner.prints.find(entry => entry.slot === key) ?? null
    readonly property string name: saved?.name ?? ""
    readonly property bool removing: owner.removing.includes(key)

    function askWhat(atX: real): void {
        const page = owner
        const slot = key
        page.menu.held = printRow
        page.menu.popup(printRow, atX, sep + bodyHeight, [
            ["Rename", () => Qt.callLater(page.beginRename, printRow)],
            ["Remove…", [`Remove “${name}”? It won’t unlock anymore.`,
                         [["Remove", () => page.remove(slot), "danger"]]], "danger"]
        ], "")
    }

    objectName: "fingerprint.print." + key
    title: name
    editReplacesTitle: true
    busy: removing
    clickable: !editing && !owner.removingAny && !owner.removingAll
    leadControl: Component {
        FingerprintMark { size: Tokens.printRowMark }
    }
    onClicked: askWhat(clickedX)
    Keys.onPressed: event => {
        if (!clickable || !ListKeys.activates(event))
            return
        event.accepted = true
        askWhat(width / 2)
    }
    Accessible.role: Accessible.ButtonMenu
    Accessible.name: name
    Accessible.onPressAction: if (clickable) askWhat(width / 2)
}
