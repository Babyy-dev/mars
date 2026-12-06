pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var bar: barTopic.data
    readonly property string background: bar.background ?? ""
    readonly property string numbering: bar.numbering ?? ""
    readonly property bool fromZero: numbering !== "from_one"
    readonly property bool moved: bar.moved === true
    readonly property var backgroundSubs: ({
        opaque: "A solid bar in the theme's colour.",
        glass: "The desktop shows through the bar, blurred.",
        islands: "The bar's items sit on glass pills, with the wallpaper between them."
    })
    readonly property var numberingSubs: ({
        from_zero: "Super+0 goes to the first workspace. The bar shows it as an icon.",
        from_one: "Super+1 goes to the first workspace, and Super+0 to the tenth."
    })

    readonly property var windowGlass: windowsTopic.data.glass ?? ({})
    readonly property var glass: windowsTopic.data.panel_glass ?? ({})
    readonly property string glassChoice: glass.choice ?? "follow"
    readonly property bool customShown: glassChoice === "custom"

    readonly property var samplePresets: {
        const windowPresets = page.windowGlass.presets ?? ({})
        const own = page.glass.presets ?? ({})
        const shown = { follow: page.windowGlass }
        for (const key in own)
            shown[key] = Object.assign({ blur: windowPresets[key]?.blur ?? 0 }, own[key])
        return shown
    }

    function setGlass(change: var, then: var): void {
        run("windows.set", change, then)
    }
    function percent(value: real): string {
        return `${value}%`
    }

    Topic { id: barTopic; name: "bar" }
    Topic { id: windowsTopic; name: "windows" }
    Topic { id: wallpaperTopic; name: "wallpaper" }

    Header {
        text: "Items"
        first: true
        trail: Component {
            Button {
                kind: "link"
                text: "Reset"
                enabled: page.moved
                onClicked: page.runFor("bar.places", "bar.reset_places", {}, null)
            }
        }
    }
    Group {
        width: parent.width
        BarPlacesEditor {
            width: parent.width
            bar: page.bar
            run: (verb, args, then) => page.runFor("bar.places", verb, args, then)
        }
    }
    Gap {}
    SettingsGroup {
        SettingsRow {
            title: "Background"
            sub: page.backgroundSubs[page.background] ?? ""
            trail: Component {
                PillRow {
                    choices: [{ key: "opaque", name: "Opaque" }, { key: "glass", name: "Glass" }, { key: "islands", name: "Islands" }]
                    chosen: page.background
                    act: (key, done) => page.runFor("bar.background", "bar.set", { background: key }, done)
                }
            }
        }
    }
    Gap {}
    SettingsGroup {
        GlassRow {
            title: "Bar & panels look"
            wallpaper: wallpaperTopic.data
            presets: page.samplePresets
            chosen: page.glassChoice
            followsWindows: true
            act: (key, done) => page.setGlass({ panel_glass: key }, done)
        }
        SliderRow {
            id: groundRow
            nested: true
            visible: page.customShown
            title: "Opacity"
            from: page.glass.least_ground ?? 10
            to: 100
            step: 1
            position: page.glass.ground ?? 0
            value: page.percent(groundRow.snappedValue)
            settle: (value, done) => page.setGlass({ panel_ground: value }, done)
        }
        SliderRow {
            id: darkenRow
            nested: true
            visible: page.customShown && !!page.windowGlass.bend_installed
            title: "Darken behind"
            from: 0
            to: 60
            step: 1
            position: page.glass.darken ?? 0
            value: page.percent(darkenRow.snappedValue)
            settle: (value, done) => page.setGlass({ panel_darken: value }, done)
        }
        SliderRow {
            id: bendRow
            nested: true
            visible: page.customShown && !!page.windowGlass.bend_installed
            title: "Bend at edges"
            from: 0
            to: 100
            step: 1
            position: page.glass.bend ?? 0
            value: page.percent(bendRow.snappedValue)
            settle: (value, done) => page.setGlass({ panel_bend: value }, done)
        }
        SettingsRow {
            nested: true
            visible: page.customShown
            title: "Light on edges"
            trail: Component {
                Switch {
                    checked: !!page.glass.rim
                    act: (on, done) => page.setGlass({ panel_rim: on }, done)
                }
            }
        }
    }
    Gap {}
    SettingsGroup {
        SettingsRow {
            title: "Workspace numbers"
            sub: page.numberingSubs[page.numbering] ?? ""
            trail: Component {
                PillRow {
                    choices: [{ key: "from_zero", name: "Start at 0" }, { key: "from_one", name: "Start at 1" }]
                    chosen: page.numbering
                    act: (key, done) => page.runFor("bar.numbering", "bar.set", { numbering: key }, done)
                }
            }
        }
        SettingsRow {
            title: "Workspace 0 icon"
            sub: page.fromZero ? "" : "Used when numbers start at 0."
            enabled: page.fromZero
            below: Component {
                GlyphChoices {
                    choices: page.bar.zero_icons ?? []
                    chosen: page.bar.zero_icon ?? null
                    act: (key, done) => page.runFor("bar.zero_icon", "bar.set", { zero_icon: key }, done)
                }
            }
        }
    }
}
