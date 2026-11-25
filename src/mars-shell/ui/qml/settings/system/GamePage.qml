pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var choices: gameTopic.data.choices ?? ({})
    readonly property bool upscalerInstalled: !!gameTopic.data.upscaler_installed
    readonly property bool overlayInstalled: !!gameTopic.data.overlay_installed
    readonly property bool upscaleOn: !!choices.upscale
    readonly property var steam: gameTopic.data.steam ?? null
    readonly property bool everyGameWrapped: !!steam && steam.games > 0 && steam.with_mars_game === steam.games
    readonly property bool everyGameUsesIt: everyGameWrapped && steam.ge_by_default !== false
    readonly property var fsrRatios: ({ "0.5": 2, "0.67": 1.5, "0.77": 1.3 })

    function set(change: var, then: var): void {
        run("gamemode.set", change, then)
    }

    function setEveryGame(on: bool, settled: var): void {
        run("gamemode.launch_options", { on: on }, settled)
    }
    function upscaledSize(): string {
        const ratio = fsrRatios[String(choices.render_scale ?? 0.67)] ?? 1.5
        const pixels = Shell.devicePixelRatio(page)
        return `${Math.round(Screen.width * pixels / ratio)}×${Math.round(Screen.height * pixels / ratio)}`
    }

    function steamCount(): string {
        if (!steam || steam.games === 0)
            return "No games installed"
        if (everyGameWrapped && steam.ge_by_default === false)
            return "GE-Proton isn't Steam's default yet"
        if (everyGameWrapped)
            return `All ${steam.games} games use it`
        if (steam.with_mars_game === 0)
            return "Steam closes and reopens to change this"
        return `${steam.with_mars_game} of ${steam.games} games use it`
    }

    Topic { id: gameTopic; name: "gamemode" }
    Component.onCompleted: Core.call("gamemode.recount", {}, () => {})

    component ChoiceSwitch: SettingsRow {
        id: choiceRow
        required property string key
        trail: Component {
            Switch {
                checked: !!page.choices[choiceRow.key]
                act: (on, done) => {
                    const change = {}
                    change[choiceRow.key] = on
                    page.set(change, done)
                }
            }
        }
    }

    Txt {
        x: page.inset + Tokens.pad
        width: page.contentWidth - 2 * Tokens.pad
        role: "sub"
        wrapMode: Text.Wrap
        text: "While a game started from Steam is the window in focus."
    }
    Gap {}
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
        ChoiceSwitch {
            key: "hold_notifications"
            title: "Hold notifications"
            sub: "They wait in the notification centre. Critical ones still show."
        }
        ChoiceSwitch {
            key: "mute_clicks"
            title: "Mute key and click sounds"
        }
        ChoiceSwitch {
            key: "keep_awake"
            title: "Keep the screen awake"
            sub: "No dimming, lock or sleep, also when you play with a controller."
        }
        ChoiceSwitch {
            key: "performance_on_battery"
            title: "Performance mode on battery"
            sub: "On the charger it is already on."
        }
    }
    Header { x: page.inset; width: page.contentWidth; text: "Picture" }
    Txt {
        x: page.inset + Tokens.pad
        width: page.contentWidth - 2 * Tokens.pad
        role: "sub"
        wrapMode: Text.Wrap
        text: "Upscaling and the overlay need mars-game %command% in a game's Steam launch options."
    }
    Gap {}
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
        SettingsRow {
            id: everyGameRow
            property bool asking: false
            visible: page.steam !== null
            title: "Use for every game"
            sub: page.steamCount()
            busy: !!page.steam && page.steam.busy
            enabled: !!page.steam && page.steam.games > 0 && !page.steam.busy
            trail: Component {
                Switch {
                    id: everyGameSwitch
                    checked: page.everyGameUsesIt
                    holdFlip: true
                    function settle(): void {
                        everyGameRow.asking = false
                        snapBack()
                    }
                    onToggled: on => {
                        everyGameRow.asking = true
                        confirmDialog.ask(on ? "Use mars-game for every game?" : "Stop using mars-game?",
                                          (on ? "Every installed game gets mars-game %command% in its launch options, so Upscale and the overlay reach it, and Windows games run on GE-Proton unless a game's Properties pick another Proton. Options a game already has are kept."
                                              : "mars-game %command% comes out of every game's launch options, and Steam's own Proton is the default again. The rest of each game's options are kept.")
                                          + " Steam closes while this happens and opens again afterwards.",
                                          "Close Steam and continue", () => {
                            everyGameRow.asking = false
                            page.setEveryGame(on, () => everyGameSwitch.settle())
                        })
                    }
                    Connections {
                        target: confirmDialog
                        function onCancelled(): void {
                            if (everyGameRow.asking)
                                everyGameSwitch.settle()
                        }
                    }
                }
            }
        }
        ChoiceSwitch {
            key: "upscale"
            title: "Upscale"
            sub: page.upscalerInstalled ? "Windows games on GE-Proton draw fewer pixels and are scaled up to the screen: more frames, a softer picture." : "GE-Proton isn't installed"
            enabled: page.upscalerInstalled
        }
        SettingsRow {
            nested: true
            title: "Render scale"
            sub: `In the game, choose Fullscreen and ${page.upscaledSize()}`
            visible: page.upscaleOn && page.upscalerInstalled
            trail: Component {
                PillRow {
                    choices: [{ key: 0.5, name: "Performance" }, { key: 0.67, name: "Balanced" }, { key: 0.77, name: "Quality" }]
                    chosen: page.choices.render_scale ?? null
                    onPicked: key => page.set({ render_scale: key }, null)
                }
            }
        }
        ChoiceSwitch {
            key: "overlay"
            title: "Performance overlay"
            sub: page.overlayInstalled ? "Frame rate, frame times, load and watts. Right Shift + F12 hides it." : "MangoHud isn't installed"
            enabled: page.overlayInstalled
        }
    }
    Gap { height: Tokens.settingsPaneBottom }
    aside: ConfirmDialog { id: confirmDialog }
}
