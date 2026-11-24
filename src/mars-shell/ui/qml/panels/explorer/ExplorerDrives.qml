pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: drives

    required property FileBrowser browser
    required property ConfirmDialog confirm
    property var rows: []
    property var ejecting: ({})
    readonly property var devices: rows.filter(drive => drive.kind !== "network")
    readonly property var shares: rows.filter(drive => drive.kind === "network")

    function go(drive: var): void {
        if (drive.mounted && drive.path)
            browser.goTo(drive.path)
        else if (drive.can.mount)
            browser.run("drives.mount", { id: drive.id }, reply => drives.browser.goTo(reply.path))
    }
    function eject(drive: var): void {
        const [verb, args] = drive.kind === "network" ? ["drives.disconnect", { path: drive.path }]
                           : [drive.can.eject ? "drives.eject" : "drives.unmount", { id: drive.id }]
        mark(drive.id, true)
        browser.notice = ""
        Core.call(verb, args, (ok, reply) => {
            drives.mark(drive.id, false)
            if (ok)
                return
            if (reply.code === "busy")
                drives.askAgain(drive, reply.detail?.apps ?? [])
            else
                drives.browser.notice = Format.failure(reply)
        })
    }
    function mark(id: string, on: bool): void {
        const next = Object.assign({}, ejecting)
        if (on)
            next[id] = true
        else
            delete next[id]
        ejecting = next
    }
    function askAgain(drive: var, apps: list<string>): void {
        const names = apps.length > 1 ? `${apps.slice(0, -1).join(", ")} and ${apps[apps.length - 1]}` : apps[0] ?? ""
        const words = apps.length === 0 ? "A program is still using it. Close it, then try again."
                    : apps.length === 1 ? `${names} is still using it. Close it, then try again.`
                    : `${names} are still using it. Close them, then try again.`
        confirm.ask(`“${drive.name}” is in use`, words, "Try Again", () => drives.eject(drive))
    }

    Repeater {
        model: [{ heading: "Devices", drives: drives.devices }, { heading: "Network", drives: drives.shares }]
        Column {
            id: group
            required property var modelData
            width: drives.width
            visible: modelData.drives.length > 0

            Header {
                inset: Tokens.small
                text: group.modelData.heading
            }
            Repeater {
                model: group.modelData.drives
                ListRow {
                    id: driveRow
                    required property var modelData
                    padX: Tokens.small
                    Accessible.name: driveRow.modelData.name
                    selected: carry.hot || (modelData.path ?? "") !== "" && modelData.path === drives.browser.folder && !drives.browser.elsewhere
                    onClicked: drives.go(modelData)
                    SideLabel {
                        glyph: Tokens.placeGlyph(driveRow.modelData.glyph)
                        text: driveRow.modelData.name
                        strong: driveRow.selected
                        Spinner {
                            width: Tokens.iconSize
                            height: Tokens.iconSize
                            visible: spinning
                            spinning: drives.ejecting[driveRow.modelData.id] === true
                        }
                        GlyphButton {
                            visible: (driveRow.modelData.can.eject || driveRow.modelData.can.unmount) && !drives.ejecting[driveRow.modelData.id]
                            glyph: Tokens.glyphEject
                            glyphSize: Tokens.iconSize
                            tip: driveRow.modelData.kind === "network" ? "Disconnect" : "Eject"
                            onClicked: drives.eject(driveRow.modelData)
                        }
                    }
                    FileCarry {
                        id: carry
                        parent: driveRow
                        anchors.fill: parent
                        browser: drives.browser
                        into: driveRow.modelData.mounted ? driveRow.modelData.path ?? "" : ""
                    }
                }
            }
        }
    }
}
