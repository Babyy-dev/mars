pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var press: windowsTopic.data.press ?? ({})
    readonly property bool pressOn: !!press.on
    readonly property bool pressInstalled: !!press.installed
    readonly property bool focusFollowsPointer: windowsTopic.data.focus_follows_pointer ?? true
    readonly property string spacing: windowsTopic.data.spacing?.choice ?? ""

    function set(change: var, then: var): void {
        run("windows.set", change, then)
    }

    Topic { id: windowsTopic; name: "windows" }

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
                    onPicked: key => page.set({ spacing: key }, null)
                }
            }
        }
        SettingsRow {
            title: "Focus follows the pointer"
            sub: page.focusFollowsPointer ? "Moving the pointer onto a window focuses it." : "A window takes focus when you click it."
            trail: Component {
                Switch {
                    checked: page.focusFollowsPointer
                    act: (on, done) => page.set({ focus_follows_pointer: on }, done)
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
                    checked: page.pressOn
                    act: (on, done) => page.set({ press: on }, done)
                }
            }
        }
    }
    Gap { height: Tokens.settingsPaneBottom }
}
