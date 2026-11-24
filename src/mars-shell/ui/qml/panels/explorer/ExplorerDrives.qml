pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: drives

    required property FileBrowser browser
    property var rows: []
    readonly property var devices: rows.filter(drive => drive.kind !== "network")
    readonly property var shares: rows.filter(drive => drive.kind === "network")

    function go(drive: var): void {
        if (drive.mounted && drive.path)
            browser.goTo(drive.path)
        else if (drive.can.mount)
            browser.run("drives.mount", { id: drive.id }, reply => drives.browser.goTo(reply.path))
    }
    function eject(drive: var): void {
        if (drive.kind === "network")
            browser.run("drives.disconnect", { path: drive.path }, null)
        else
            browser.run(drive.can.eject ? "drives.eject" : "drives.unmount", { id: drive.id }, null)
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
                    selected: carry.hot || (modelData.path ?? "") !== "" && modelData.path === drives.browser.folder && !drives.browser.elsewhere
                    onClicked: drives.go(modelData)
                    SideLabel {
                        glyph: Tokens.placeGlyph(driveRow.modelData.glyph)
                        text: driveRow.modelData.name
                        strong: driveRow.selected
                        GlyphButton {
                            visible: driveRow.modelData.can.eject || driveRow.modelData.can.unmount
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
