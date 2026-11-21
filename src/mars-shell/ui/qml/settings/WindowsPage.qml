pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    readonly property var press: windowsTopic.data.press ?? ({})
    readonly property bool pressOn: !!press.on
    readonly property bool pressInstalled: !!press.installed
    readonly property bool focusFollowsPointer: windowsTopic.data.focus_follows_pointer ?? true
    readonly property string spacing: windowsTopic.data.spacing?.choice ?? ""
    property string error

    function set(change: var, settled: var): void {
        error = ""
        Core.call("windows.set", change, (ok, reply) => {
            settled()
            if (!ok)
                page.error = reply.msg ?? reply.code ?? ""
        })
    }

    Topic { id: windowsTopic; name: "windows" }

    Txt {
        id: failure
        x: page.inset + Tokens.pad
        y: Tokens.settingsPaneX
        width: page.contentWidth - 2 * Tokens.pad
        visible: text !== ""
        role: "error"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        y: page.error !== "" ? failure.y + failure.implicitHeight : 0
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        ScrollBox {
            anchors.fill: parent
            maxHeight: height

            Gap { height: Tokens.settingsPaneX }
            SettingsGroup {
                x: page.inset
                width: page.contentWidth
                SettingsRow {
                    title: "Spacing"
                    sub: "Room around and between windows"
                    trail: Component {
                        PillRow {
                            choices: [{ key: "none", name: "None" }, { key: "compact", name: "Compact" }, { key: "roomy", name: "Roomy" }]
                            chosen: page.spacing
                            onPicked: key => page.set({ spacing: key }, () => {})
                        }
                    }
                }
                SettingsRow {
                    title: "Focus follows the pointer"
                    sub: page.focusFollowsPointer ? "Moving the pointer onto a window focuses it." : "A window takes focus when you click it."
                    trail: Component {
                        Switch {
                            id: focusSwitch
                            checked: page.focusFollowsPointer
                            onToggled: on => page.set({ focus_follows_pointer: on }, () => focusSwitch.checked = Qt.binding(() => page.focusFollowsPointer))
                        }
                    }
                }
                SettingsRow {
                    title: "Press in on click"
                    sub: page.pressInstalled || !windowsTopic.ready
                        ? "A window dents in a little where you click or tap it."
                        : "The mars-press plugin isn't loaded in Hyprland."
                    enabled: page.pressInstalled
                    trail: Component {
                        Switch {
                            id: pressSwitch
                            checked: page.pressOn
                            onToggled: on => page.set({ press: on }, () => pressSwitch.checked = Qt.binding(() => page.pressOn))
                        }
                    }
                }
            }
            Gap { height: Tokens.settingsPaneBottom }
        }
    }
}
