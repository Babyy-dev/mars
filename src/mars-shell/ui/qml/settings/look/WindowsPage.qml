pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var press: windowsTopic.data.press ?? ({})
    readonly property bool pressOn: !!press.on
    readonly property bool pressInstalled: !!press.installed
    readonly property var throwWindows: windowsTopic.data.throw ?? ({})
    readonly property bool throwOn: !!throwWindows.on
    readonly property bool throwInstalled: !!throwWindows.installed
    readonly property bool throwShown: throwOn && throwInstalled
    readonly property string throwCarry: throwWindows.carry ?? ""
    readonly property real throwCarrySeconds: throwWindows.carry_seconds ?? 0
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
        SettingsRow {
            title: "Throw windows"
            sub: page.throwInstalled || !windowsTopic.ready
                ? "Let go of a floating window mid-move and it glides on; thrown at an edge, it stays there."
                : "The mars-fling2snap plugin isn't loaded in Hyprland."
            enabled: page.throwInstalled
            trail: Component {
                Switch {
                    checked: page.throwOn
                    act: (on, done) => page.set({ throw: on }, done)
                }
            }
        }
        SettingsRow {
            nested: true
            title: "How far a throw carries"
            visible: page.throwShown
            trail: Component {
                PillRow {
                    choices: [{ key: "short", name: "Short" }, { key: "medium", name: "Medium" }, { key: "far", name: "Far" }]
                    chosen: page.throwCarry
                    onPicked: key => page.set({ throw_carry: key }, null)
                }
            }
            below: page.throwShown ? throwDemo : null
        }
    }
    Gap { height: Tokens.settingsPaneBottom }

    Component {
        id: throwDemo
        ThrowDemo { carry: page.throwCarrySeconds }
    }
}
