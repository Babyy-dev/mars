pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    readonly property var choices: gameTopic.data.choices ?? ({})
    readonly property bool upscalerInstalled: !!gameTopic.data.upscaler_installed
    readonly property bool overlayInstalled: !!gameTopic.data.overlay_installed
    readonly property bool upscaleOn: !!choices.upscale
    readonly property var steam: gameTopic.data.steam ?? null
    readonly property bool everyGameUsesIt: !!steam && steam.games > 0 && steam.with_mars_game === steam.games
    property string error

    function set(change: var, settled: var): void {
        error = ""
        Core.call("gamemode.set", change, (ok, reply) => {
            settled()
            if (!ok)
                page.error = reply.msg ?? reply.code ?? ""
        })
    }

    function setEveryGame(on: bool, settled: var): void {
        error = ""
        Core.call("gamemode.launch_options", { on: on }, (ok, reply) => {
            settled()
            if (!ok)
                page.error = reply.msg ?? reply.code ?? ""
        })
    }
    function steamCount(): string {
        if (!steam || steam.games === 0)
            return "No games installed"
        if (steam.with_mars_game === steam.games)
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
                id: choiceSwitch
                checked: !!page.choices[choiceRow.key]
                onToggled: on => {
                    const change = {}
                    change[choiceRow.key] = on
                    page.set(change, () => choiceSwitch.checked = Qt.binding(() => !!page.choices[choiceRow.key]))
                }
            }
        }
    }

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
                            function settle(): void {
                                everyGameRow.asking = false
                                checked = Qt.binding(() => page.everyGameUsesIt)
                            }
                            onToggled: on => {
                                everyGameRow.asking = true
                                confirmDialog.ask(on ? "Use mars-game for every game?" : "Stop using mars-game?",
                                                  (on ? "Every installed game gets mars-game %command% in its launch options, so Upscale and the overlay reach it. Options a game already has are kept."
                                                      : "mars-game %command% comes out of every game's launch options. The rest of each game's options are kept.")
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
                    sub: page.upscalerInstalled ? "The game draws fewer pixels and is scaled up to the screen: more frames, a softer picture." : "gamescope isn't installed"
                    enabled: page.upscalerInstalled
                }
                SettingsRow {
                    nested: true
                    title: "Render scale"
                    visible: page.upscaleOn && page.upscalerInstalled
                    trail: Component {
                        PillRow {
                            choices: [{ key: 0.5, name: "Performance" }, { key: 0.67, name: "Balanced" }, { key: 0.77, name: "Quality" }]
                            chosen: page.choices.render_scale ?? null
                            onPicked: key => page.set({ render_scale: key }, () => {})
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
        }
    }
    ConfirmDialog { id: confirmDialog }
}
