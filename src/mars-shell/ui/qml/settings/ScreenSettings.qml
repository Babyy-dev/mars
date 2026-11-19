pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: screen

    required property var thing
    required property var things
    required property var backlight
    required property var wallpaper
    required property Menu menu
    required property var act

    readonly property string thingId: thing.id ?? ""
    readonly property string use: thing.use ?? "off"
    readonly property var main: things.find(entry => entry.use === "main") ?? null
    readonly property bool placed: use === "main" || use === "extend"
    readonly property bool anotherLit: things.some(entry => entry.id !== thingId && entry.use !== "off")
    readonly property int arrangedCount: things.filter(entry => entry.use === "main" || entry.use === "extend").length
    readonly property var sizes: thing.sizes ?? []
    readonly property var resolutions: thing.resolutions ?? []
    readonly property var rates: thing.rates ?? []
    readonly property var shownSize: sizes[thing.size ?? 0] ?? null

    readonly property bool showsUse: use !== "main" || anotherLit
    readonly property bool showsSize: sizes.length > 1 && use !== "mirror"
    readonly property bool showsBrightness: !!thing.backlight && backlight !== null
    readonly property bool showsResolution: resolutions.length > 1
    readonly property bool showsRate: rates.length > 1
    readonly property bool showsRotation: !thing.internal && use !== "mirror"
    readonly property bool showsSmooth: !!thing.smooth?.capable
    readonly property bool showsHdr: !!thing.hdr?.capable
    readonly property bool showsWorkspaces: placed && arrangedCount > 1

    function set(key: string, value: var): void {
        const change = { id: thingId }
        change[key] = value
        act("arrangement.set", change, null)
    }
    function uses(): var {
        if (use === "main")
            return [["Main display", "main"], ["Extended display", "extend"], null, ["Turn off", "off"]]
        return [["Main display", "main"], ["Extended display", "extend"], [`Mirror for ${main ? main.name : ""}`, "mirror"], null, ["Turn off", "off"]]
    }
    function useAs(choice: string): void {
        if (choice === "main")
            act("arrangement.main", { id: thingId }, null)
        else
            act("arrangement.use", { id: thingId, use: choice }, null)
    }
    function hertz(rate: real): string {
        return `${Number(rate.toFixed(2))} Hz`
    }
    function chooseProfile(): void {
        act("arrangement.profile.choose", { id: thingId }, null)
    }

    spacing: 0

    Column {
        x: Tokens.pad
        width: parent.width - 2 * Tokens.pad
        Txt {
            width: parent.width
            role: "headline"
            elide: Text.ElideRight
            text: screen.thing.name ?? ""
        }
        Txt {
            width: parent.width
            visible: text !== ""
            role: "sub"
            elide: Text.ElideRight
            text: screen.thing.detail ?? ""
        }
    }
    Gap {}

    SettingsGroup {
        width: parent.width
        visible: screen.showsUse || screen.showsSize || screen.showsBrightness
        SettingsRow {
            title: "Use as"
            visible: screen.showsUse
            pickMenu: screen.menu
            pickOptions: screen.uses()
            pickChosen: screen.use
            onPickMade: choice => screen.useAs(choice)
        }
        SettingsRow {
            title: "Size"
            visible: screen.showsSize
            value: screen.shownSize ? `Looks like ${screen.shownSize.width} × ${screen.shownSize.height}` : ""
            valueNum: true
            below: Component {
                SizeScreens {
                    wallpaper: screen.wallpaper
                    sizes: screen.sizes
                    chosen: screen.thing.size ?? 0
                    best: screen.thing.best ?? 0
                    onPicked: index => screen.set("size", index)
                }
            }
        }
        SliderRow {
            id: brightness
            title: "Brightness"
            visible: screen.showsBrightness
            position: screen.backlight ? screen.backlight.level : 0
            value: `${Math.round(brightness.shownPosition * 100)}%`
            onSlid: level => screen.act("display.brightness", { set: level }, null)
        }
    }
    Gap { visible: screen.showsResolution || screen.showsRate || screen.showsRotation || screen.showsSmooth }

    SettingsGroup {
        width: parent.width
        visible: screen.showsResolution || screen.showsRate || screen.showsRotation || screen.showsSmooth
        SettingsRow {
            title: "Resolution"
            visible: screen.showsResolution
            pickMenu: screen.menu
            pickOptions: screen.resolutions.map((entry, i) => i === 0 ? ["Default", entry.key, `${entry.width} × ${entry.height}`]
                                                                          : [`${entry.width} × ${entry.height}`, entry.key])
            pickChosen: screen.thing.resolution
            onPickMade: key => screen.set("resolution", key)
        }
        SettingsRow {
            title: "Refresh rate"
            visible: screen.showsRate
            pickMenu: screen.menu
            pickOptions: screen.rates.map(rate => [screen.hertz(rate), rate])
            pickChosen: screen.thing.rate
            onPickMade: rate => screen.set("rate", rate)
        }
        SettingsRow {
            title: "Rotation"
            visible: screen.showsRotation
            pickMenu: screen.menu
            pickOptions: [["Standard", 0], ["90°", 90], ["180°", 180], ["270°", 270]]
            pickChosen: screen.thing.rotation ?? 0
            onPickMade: turn => screen.set("rotation", turn)
        }
        SettingsRow {
            title: "Smooth video and games"
            sub: screen.thing.smooth?.at_next_login ? "Changes at your next login" : "Follows the frame rate of fullscreen video or a game"
            visible: screen.showsSmooth
            trail: Component {
                Switch {
                    id: smoothSwitch
                    checked: !!screen.thing.smooth?.on
                    onToggled: on => screen.act("arrangement.set", { id: screen.thingId, smooth: on },
                                                () => smoothSwitch.checked = Qt.binding(() => !!screen.thing.smooth?.on))
                }
            }
        }
    }
    Gap {}

    SettingsGroup {
        width: parent.width
        SettingsRow {
            title: "Colour"
            pickMenu: screen.menu
            pickOptions: [["Vivid", "vivid"], ["True to life", "true"]]
            pickChosen: screen.thing.colour
            onPickMade: colour => screen.set("colour", colour)
        }
        SettingsRow {
            title: "Colour profile"
            pickMenu: screen.menu
            pickOptions: screen.thing.profile ? [[screen.thing.profile, "kept"], ["None", "none"], null, ["Choose another…", "choose"]]
                                          : [["None", "none"], null, ["Choose…", "choose"]]
            pickChosen: screen.thing.profile ? "kept" : "none"
            onPickMade: choice => choice === "none" ? screen.act("arrangement.profile", { id: screen.thingId }, null) : screen.chooseProfile()
        }
        SettingsRow {
            title: "Colour depth"
            visible: screen.showsHdr
            pickMenu: screen.menu
            pickOptions: [["8-bit", 8], ["10-bit", 10]]
            pickChosen: screen.thing.depth
            onPickMade: depth => screen.set("depth", depth)
        }
        SettingsRow {
            title: "High dynamic range"
            visible: screen.showsHdr
            trail: Component {
                Switch {
                    id: hdrSwitch
                    checked: !!screen.thing.hdr?.on
                    onToggled: on => screen.act("arrangement.set", { id: screen.thingId, hdr: on },
                                                () => hdrSwitch.checked = Qt.binding(() => !!screen.thing.hdr?.on))
                }
            }
        }
    }
    Gap { visible: screen.showsWorkspaces }

    SettingsGroup {
        width: parent.width
        visible: screen.showsWorkspaces
        SettingsRow {
            title: "Workspaces that open here"
            pickMenu: screen.menu
            pickOptions: [["Any", "any"], ["1 to 5", "1-5"], ["6 to 10", "6-10"]]
            pickChosen: screen.thing.workspaces
            onPickMade: workspaces => screen.set("workspaces", workspaces)
        }
    }
}
