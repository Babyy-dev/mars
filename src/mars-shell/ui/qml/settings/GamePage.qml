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
    property string error

    function set(change: var, settled: var): void {
        error = ""
        Core.call("gamemode.set", change, (ok, reply) => {
            settled()
            if (!ok)
                page.error = reply.msg ?? reply.code ?? ""
        })
    }

    Topic { id: gameTopic; name: "gamemode" }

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
            Group {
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
                text: "These two apply to games whose Steam launch options are mars-game %command%."
            }
            Gap {}
            Group {
                x: page.inset
                width: page.contentWidth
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
}
