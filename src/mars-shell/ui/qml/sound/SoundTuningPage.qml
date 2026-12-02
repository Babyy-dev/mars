pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Sound panel
    required property SoundNames names
    required property Menu menu
    name: "tuning"
    title: panel.tunedIsMic ? "Voice Effects" : "Tuning"

    readonly property var tuning: panel.tuning
    readonly property var effects: panel.effectsState
    readonly property var ownPresets: effects.own_presets ?? []
    readonly property var builtIn: mic ? names.inputPresets : names.outputPresets
    readonly property var presetKeys: (effects.preset_order ?? []).filter(key => !(key in names.presets) || builtIn.indexOf(key) >= 0)
    readonly property bool ownChosen: !!tuning && ownPresets.indexOf(tuning.preset) >= 0
    readonly property bool mic: panel.tunedIsMic
    readonly property bool running: mic ? effects.listening === panel.tuned && !!effects.listening_live
                                        : effects.running === panel.tuned && !!effects.live
    readonly property bool bypassed: mic ? !!effects.bypassed_input : !!effects.bypassed

    function presetName(key: string): string {
        return names.presets[key] ?? key
    }
    function status(): string {
        if (effects.missing && effects.missing.length)
            return "Effects need swh-plugins, which isn't installed. setup.sh installs it."
        if (effects.failed)
            return effects.failed
        if (!panel.rack.some(stage => stage.on))
            return "No effects are on, so nothing runs."
        if (mic)
            return effects.listening === panel.tuned ? "" : "Voice effects run while this is the microphone."
        return effects.running === panel.tuned ? "" : "Effects run while this is the output."
    }
    function bypass(on: bool): void {
        if (running)
            Core.call("audio.effects.bypass", { on: on, input: mic }, Core.logged("sound: bypass"))
    }

    Reorder {
        id: stageOrder
        onMoved: (from, to) => page.panel.editEffects("audio.effects.move", { from: from, to: to }, null)
    }
    Connections {
        target: page.panel
        function onRackChanged() { stageOrder.commit() }
    }

    ScrollBox {
        width: parent.width
        maxHeight: Math.max(page.panel.mainHeight - Tokens.navHeight, Tokens.tallPageMaxHeight)

        PillRow {
            objectName: "sound.preset"
            width: parent.width
            choices: page.presetKeys.map(key => ({ key: key, name: page.presetName(key) }))
            chosen: page.tuning ? page.tuning.preset : null
            reorderable: true
            act: (key, done) => presetRows.pick(key, done)
            onMoved: (from, to) => presetRows.arrange(from, to)
        }
        Footer {
            visible: !!page.tuning && page.tuning.edited
            text: `Edited from ${page.presetName(page.tuning ? page.tuning.preset : "")}. Pick it again to go back.`
        }

        Gap { wide: false; visible: curve.visible }
        ResponseCurve {
            id: curve
            width: parent.width
            visible: points.length > 0
            points: page.tuning && page.tuning.curve ? page.tuning.curve : []
            lowest: page.effects.curve_range ? page.effects.curve_range[0] : 20
            highest: page.effects.curve_range ? page.effects.curve_range[1] : 20000
        }

        Header { text: "Effects, in Order" }
        Group {
            width: parent.width
            Repeater {
                model: page.panel.rack.length
                SettingsRow {
                    id: stageRow
                    required property int index
                    readonly property var stage: page.panel.rack[index] ?? ({ kind: "", on: false })
                    objectName: "sound.stage." + index
                    lead: Tokens.glyphGrip
                    z: stageOrder.from === index ? 1 : 0
                    transform: Reordered { order: stageOrder; index: stageRow.index }
                    ReorderGrip {
                        objectName: "sound.stage.grip." + stageRow.index
                        order: stageOrder
                        row: stageRow
                        index: stageRow.index
                        count: page.panel.rack.length
                    }
                    title: page.names.kinds[stage.kind] ?? stage.kind
                    sub: page.names.summary(stage)
                    subNum: true
                    faded: !stage.on
                    chevron: true
                    clickable: true
                    onClicked: page.panel.openStage(stageRow.index)
                    trail: Component {
                        Switch {
                            checked: stageRow.stage.on
                            act: (on, done) => page.panel.editEffects("audio.effects.set", { path: `/${stageRow.index}/on`, value: on }, done)
                        }
                    }
                }
            }
            SettingsRow {
                visible: page.panel.rack.length === 0
                title: "No Effects"
                sub: page.mic ? "Apps hear the microphone untouched" : `Sound goes to ${page.panel.deviceLabel(page.panel.tuned)} untouched`
                faded: true
            }
            SettingsRow {
                objectName: "sound.add"
                title: "Add Effect…"
                titleColor: Theme.accent
                clickable: true
                onClicked: page.pages.enter("add")
            }
        }
        Footer { visible: text !== ""; text: page.status() }

        Gap {}
        Group {
            width: parent.width
            PresetRows {
                id: presetRows
                prefix: "audio.effects"
                run: page.panel.editEffects
                menu: page.menu
                names: page.presetKeys
                chosen: page.tuning ? page.tuning.preset : ""
                own: page.ownChosen
            }
        }

        Gap { visible: page.running }
        Button {
            objectName: "sound.untuned"
            visible: page.running
            width: parent.width
            text: page.mic ? (page.bypassed ? "Apps Hear the Raw Mic" : "Hold for the Raw Mic")
                           : (page.bypassed ? "Playing Untuned" : "Hold to Hear It Untuned")
            onDownChanged: page.bypass(down)
        }
    }
}
