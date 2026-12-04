pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var throwWindows: windowsTopic.data.throw ?? ({})
    readonly property bool throwOn: !!throwWindows.on
    readonly property bool throwInstalled: !!throwWindows.installed
    readonly property bool throwShown: throwOn && throwInstalled
    readonly property string throwCarry: throwWindows.carry ?? ""
    readonly property real throwCarrySeconds: throwWindows.carry_seconds ?? 0
    readonly property bool focusFollowsPointer: windowsTopic.data.focus_follows_pointer ?? true
    readonly property string spacing: windowsTopic.data.spacing?.choice ?? ""
    readonly property var glass: windowsTopic.data.glass ?? ({})
    readonly property string glassChoice: glass.choice ?? "frosted"
    readonly property bool customShown: glassChoice === "custom"
    readonly property var solidApps: windowsTopic.data.solid_apps ?? []
    readonly property list<string> solidClasses: solidApps.map(app => app.class)

    function set(change: var, then: var): void {
        run("windows.set", change, then)
    }
    function percent(value: real): string {
        return `${value}%`
    }
    function setSolidApps(apps: list<string>): void {
        set({ solid_apps: apps }, null)
    }
    function offerApps(item: Item): void {
        run("windows.open_apps", {}, (ok, reply) => {
            if (!ok)
                return
            const open = reply.apps ?? []
            const offered = reply.full
                ? [["The list is full. Remove an app first.", null, "disabled"]]
                : open.length > 0
                ? open.map(app => [app.name, () => page.setSolidApps(page.solidClasses.concat([app.class]))])
                : [["No other apps are open", null, "disabled"]]
            menu.under(item, offered, "")
        })
    }

    Topic { id: windowsTopic; name: "windows" }
    Topic { id: wallpaperTopic; name: "wallpaper" }
    aside: Menu { id: menu }

    SettingsGroup {
        GlassRow {
            wallpaper: wallpaperTopic.data
            presets: page.glass.presets ?? ({})
            chosen: page.glassChoice
            act: (key, done) => page.set({ glass: key }, done)
        }
        SliderRow {
            id: focusedRow
            nested: true
            visible: page.customShown
            title: "Focused window"
            from: 50
            to: 100
            step: 1
            position: page.glass.focused ?? 0
            value: page.percent(focusedRow.snappedValue)
            settle: (value, done) => page.set({ glass_focused: value }, done)
        }
        SliderRow {
            id: othersRow
            nested: true
            visible: page.customShown
            title: "Other windows"
            from: 40
            to: 100
            step: 1
            position: page.glass.others ?? 0
            value: page.percent(othersRow.snappedValue)
            settle: (value, done) => page.set({ glass_others: value }, done)
        }
        SliderRow {
            id: blurRow
            nested: true
            visible: page.customShown
            title: "Blur"
            from: 0
            to: 100
            step: 1
            position: page.glass.blur ?? 0
            value: blurRow.snappedValue > 0 ? page.percent(blurRow.snappedValue) : "Off"
            settle: (value, done) => page.set({ glass_blur: value }, done)
        }
        SliderRow {
            id: darkenRow
            nested: true
            visible: page.customShown
            title: "Darken behind"
            from: 0
            to: 60
            step: 1
            position: page.glass.darken ?? 0
            value: page.percent(darkenRow.snappedValue)
            settle: (value, done) => page.set({ glass_darken: value }, done)
        }
        SliderRow {
            id: bendRow
            nested: true
            visible: page.customShown && !!page.glass.bend_installed
            title: "Bend at edges"
            from: 0
            to: 100
            step: 1
            position: page.glass.bend ?? 0
            value: page.percent(bendRow.snappedValue)
            settle: (value, done) => page.set({ glass_bend: value }, done)
        }
        SettingsRow {
            nested: true
            visible: page.customShown
            title: "Light on edges"
            trail: Component {
                Switch {
                    checked: !!page.glass.rim
                    act: (on, done) => page.set({ glass_rim: on }, done)
                }
            }
        }
        SettingsRow {
            title: "Spacing"
            sub: "Room around and between windows"
            trail: Component {
                PillRow {
                    choices: [{ key: "none", name: "None" }, { key: "compact", name: "Compact" }, { key: "roomy", name: "Roomy" }]
                    chosen: page.spacing
                    act: (key, done) => page.set({ spacing: key }, done)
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
                    act: (key, done) => page.set({ throw_carry: key }, done)
                }
            }
            below: page.throwShown ? throwDemo : null
        }
    }

    Header { text: "Always solid" }
    SettingsGroup {
        Repeater {
            model: page.solidApps
            SettingsRow {
                id: appRow
                required property var modelData
                title: appRow.modelData.name
                iconNames: appRow.modelData.icon !== "" ? [appRow.modelData.icon] : null
                lead: Tokens.glyphApps
                trail: Component {
                    Button {
                        text: "Remove"
                        filled: true
                        onClicked: page.setSolidApps(page.solidClasses.filter(app => app !== appRow.modelData.class))
                    }
                }
            }
        }
        SettingsRow {
            title: "These never show the desk through."
            titleColor: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            trail: Component {
                Button {
                    id: addButton
                    text: "Add app…"
                    filled: true
                    onClicked: page.offerApps(addButton)
                }
            }
        }
    }

    Component {
        id: throwDemo
        ThrowDemo { carry: page.throwCarrySeconds }
    }
}
