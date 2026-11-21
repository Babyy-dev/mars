pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    readonly property var arrangement: arrangementTopic.data
    readonly property var things: arrangement.things ?? []
    readonly property var devices: arrangement.devices ?? []
    readonly property var device: devices.find(entry => entry.id === picked) ?? null
    readonly property var choices: arrangement.choices ?? ({})
    readonly property var trying: arrangement.trying ?? null
    readonly property var backlight: displayTopic.data.backlight ?? null
    readonly property var thing: things.find(entry => entry.id === picked && entry.use !== "off")
                                 ?? things.find(entry => entry.use !== "off" && !entry.internal)
                                 ?? things.find(entry => entry.use === "main") ?? null
    property string picked
    property string error
    property bool answered: false

    function failure(reply: var): string {
        return reply.msg ?? reply.code ?? ""
    }
    function call(verb: string, args: var, settled: var): void {
        error = ""
        Core.call(verb, args, (ok, reply) => {
            if (settled)
                settled()
            if (!ok)
                page.error = page.failure(reply)
        })
    }
    function goingBack(): string {
        const left = trying ? trying.left : 0
        return `Going back in ${left} ${left === 1 ? "second" : "seconds"}.`
    }
    function followTrial(): void {
        if (trying === null) {
            answered = false
            keep.withdraw()
            return
        }
        if (answered)
            return
        if (!keep.isOpen)
            keep.ask("Keep these settings?", goingBack(), "Keep", () => {
                page.answered = true
                page.call("arrangement.keep", {}, null)
            })
        keep.text = goingBack()
    }
    onTryingChanged: followTrial()

    Topic { id: arrangementTopic; name: "arrangement" }
    Topic { id: displayTopic; name: "display" }
    Topic { id: wallpaperTopic; name: "wallpaper" }
    Menu { id: rowMenu }

    PageTitle {
        id: title
        x: page.inset + Tokens.pad
        y: Tokens.settingsPaneX
        glyph: Tokens.glyphArrangement
        text: "Arrangement"
    }

    ArrangementPicture {
        id: picture
        x: page.inset
        y: title.y + title.height + Tokens.groupGap
        width: page.contentWidth
        height: Tokens.arrangementPicture
        visible: page.things.length > 0
        things: page.things
        devices: page.devices
        wallpaper: wallpaperTopic.data
        picked: page.device ? page.device.id : page.thing ? page.thing.id : ""
        menu: rowMenu
        onChose: id => page.picked = id
        onPlaced: (id, at, settled) => page.call("arrangement.place", { id: id, x: at.x, y: at.y }, settled)
        onMadeMain: id => page.call("arrangement.main", { id: id }, null)
        onTurnedOn: id => {
            page.picked = id
            page.call("arrangement.use", { id: id, use: "extend" }, null)
        }
        onAdvanced: advancedDialog.open()
    }

    Txt {
        id: failure
        x: page.inset + Tokens.pad
        y: picture.y + picture.height
        width: page.contentWidth - 2 * Tokens.pad
        height: text !== "" ? implicitHeight : 0
        topPadding: Tokens.pad
        visible: text !== ""
        role: "error"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        y: failure.y + failure.height
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        ScrollBox {
            anchors.fill: parent
            maxHeight: height
            visible: page.thing !== null

            Gap {}
            DeviceSettings {
                x: page.inset
                width: page.contentWidth
                visible: page.device !== null
                thing: page.device ?? ({})
                act: page.call
            }
            ScreenSettings {
                visible: page.device === null
                x: page.inset
                width: page.contentWidth
                thing: page.thing ?? ({})
                things: page.things
                backlight: page.backlight
                wallpaper: wallpaperTopic.data
                menu: rowMenu
                act: page.call
            }
            Gap { height: Tokens.settingsPaneBottom }
        }
    }

    WindowDialog {
        id: advancedDialog
        title: "Advanced"
        firstFocus: doneButton
        buttons: Button {
            id: doneButton
            kind: "primary"
            text: "Done"
            onClicked: advancedDialog.close()
        }
        SettingsGroup {
            width: parent.width
            SettingsRow {
                title: "When the lid closes with a screen connected"
                pickMenu: rowMenu
                pickOptions: [["Keep working", "keep"], ["Sleep", "sleep"]]
                pickChosen: page.choices.lid
                onPickMade: lid => page.call("arrangement.choose", { lid: lid }, null)
            }
            SettingsRow {
                title: "When a new screen is plugged in"
                pickMenu: rowMenu
                pickOptions: [["Ask", "ask"], ["Extend", "extend"], ["Mirror", "mirror"]]
                pickChosen: page.choices.new_screen
                onPickMade: choice => page.call("arrangement.choose", { new_screen: choice }, null)
            }
            SettingsRow {
                title: "Remember the arrangement for each set of screens"
                trail: Component {
                    Switch {
                        id: rememberSwitch
                        checked: !!page.choices.remember
                        onToggled: on => page.call("arrangement.choose", { remember: on },
                                                   () => rememberSwitch.checked = Qt.binding(() => !!page.choices.remember))
                    }
                }
            }
            SettingsRow {
                title: "Silence notifications while mirroring"
                trail: Component {
                    Switch {
                        id: quietSwitch
                        checked: !!page.choices.quiet_while_mirroring
                        onToggled: on => page.call("arrangement.choose", { quiet_while_mirroring: on },
                                                   () => quietSwitch.checked = Qt.binding(() => !!page.choices.quiet_while_mirroring))
                    }
                }
            }
        }
    }

    ConfirmDialog {
        id: keep
        cancelText: "Go back"
        onCancelled: {
            page.answered = true
            page.call("arrangement.revert", {}, null)
        }
    }
}
