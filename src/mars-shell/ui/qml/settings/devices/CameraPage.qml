pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var camera: cameraTopic.data
    readonly property var presets: camera.presets ?? []
    readonly property var ranges: camera.ranges ?? ({})
    readonly property var values: camera.values ?? ({})
    readonly property string preset: camera.preset ?? ""
    readonly property bool known: camera.ranges !== undefined
    readonly property list<string> cameraKeys: ["exposure", "shadows", "denoise"]
    readonly property list<string> lookKeys: ["saturation", "contrast", "brightness", "skin", "sharpness"]
    readonly property list<string> percentKeys: ["saturation", "contrast"]
    readonly property list<string> offAtZeroKeys: ["skin", "denoise"]
    readonly property var labels: ({
        "exposure": ["Exposure", ""],
        "shadows": ["Shadows", "Lifts dark areas without blowing out a window"],
        "saturation": ["Saturation", ""],
        "contrast": ["Contrast", ""],
        "brightness": ["Brightness", ""],
        "skin": ["Skin tone", "Warms and evens faces only"],
        "denoise": ["Noise reduction", "Averages the still parts of the picture over several frames. Costs some processor time"],
        "sharpness": ["Sharpness", "Left softens, right sharpens and shows more grain"]
    })
    readonly property var fpsNames: ({ "30": "Smooth · 30", "15": "Less grain · 15" })
    readonly property var warmths: [{ key: -100, name: "Cool" }, { key: 0, name: "Auto" }, { key: 50, name: "Warm" }, { key: 100, name: "Extra warm" }]

    function shown(key: string, value: real): string {
        const whole = Math.round(value)
        if (percentKeys.includes(key))
            return `${whole}%`
        if (offAtZeroKeys.includes(key))
            return whole === 0 ? "Off" : `${whole}`
        return whole > 0 ? `+${whole}` : whole < 0 ? `−${-whole}` : "0"
    }
    function listed(names: var): string {
        return names.length === 1 ? names[0] : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`
    }
    function status(): string {
        if (camera.switched_off)
            return "The camera is switched off. Fn+F11 switches it back on."
        const others = camera.apps ?? []
        if (others.length > 0)
            return `${listed(others)} ${others.length === 1 ? "is" : "are"} also using the camera`
        return preview.showing ? "" : "Starting the camera…"
    }
    Topic { id: cameraTopic; name: "camera" }
    aside: Menu { id: pageMenu }

    component ValueRow: SliderRow {
        id: valueRow
        required property string modelData
        readonly property var range: page.ranges[modelData] ?? ({})
        title: page.labels[modelData][0]
        sub: page.labels[modelData][1]
        from: range.min ?? 0
        to: range.max ?? 1
        step: range.step ?? 1
        position: page.values[modelData] ?? range.neutral ?? 0
        value: page.shown(modelData, snappedValue)
        act: (amount, done) => page.runFor(`camera.${valueRow.modelData}`, "camera.set", { values: { [valueRow.modelData]: amount } }, done)
    }

    head: [
        VideoCompare {
            id: preview
            width: Math.min(parent.width, Math.round(page.height * Tokens.previewShare * Tokens.cameraAspect))
            height: Math.round(width / Tokens.cameraAspect)
            x: Math.round((parent.width - width) / 2)
            source: "camera"
            before: "Camera"
            after: "With your look"
        },
        PageNote {
            y: preview.y + preview.height
            topPadding: Tokens.pad
            horizontalAlignment: Text.AlignHCenter
            text: page.status()
        }
    ]

    listShown: page.known

    Gap {}
    SettingsGroup {
        SettingsRow {
            title: "Preset"
            sub: page.camera.edited ? `Edited from ${page.preset}. Pick it again to go back.` : ""
            below: Component {
                PillRow {
                    choices: page.presets.map(entry => ({ key: entry.name, name: entry.name }))
                    chosen: page.preset !== "" ? page.preset : null
                    reorderable: true
                    act: (name, done) => presetRows.pick(name, done)
                    onMoved: (from, to) => presetRows.arrange(from, to)
                }
            }
        }
        PresetRows {
            id: presetRows
            prefix: "camera"
            run: page.run
            menu: pageMenu
            names: page.presets.map(entry => entry.name)
            chosen: page.preset
            own: page.presets.some(entry => entry.own && entry.name === page.preset)
            onFailed: why => page.showFailure("camera.save", why)
        }
    }
    Gap {}
    SettingsGroup {
        SettingsRow {
            title: "Frame rate"
            sub: "Fewer frames let each one take in more light. Saves little power."
            below: Component {
                PillRow {
                    choices: (page.camera.fps_choices ?? []).map(fps => ({ key: fps, name: page.fpsNames[fps] ?? `${fps} fps` }))
                    chosen: page.camera.fps ?? null
                    act: (fps, done) => page.runFor("camera.fps", "camera.set", { fps: fps }, done)
                }
            }
        }
    }

    Header { text: "Camera"; above: Tokens.groupGap }
    SettingsGroup {
        SettingsRow {
            title: "Mirror"
            sub: "Flips the picture left to right, for every app"
            trail: Component {
                Switch {
                    checked: !!page.camera.mirror
                    act: (on, done) => page.runFor("camera.mirror", "camera.set", { mirror: on }, done)
                }
            }
        }
        SettingsRow {
            title: "Warmth"
            sub: "Auto follows the room's light. The others settle in a second or two."
            below: Component {
                PillRow {
                    choices: page.warmths
                    chosen: page.warmths.some(entry => entry.key === page.values.warmth) ? page.values.warmth : null
                    act: (warmth, done) => page.runFor("camera.warmth", "camera.set", { values: { warmth: warmth } }, done)
                }
            }
        }
        Repeater {
            model: page.cameraKeys
            ValueRow {}
        }
    }

    Header { text: "Look"; above: Tokens.groupGap }
    SettingsGroup {
        Repeater {
            model: page.lookKeys
            ValueRow {}
        }
    }

    Header { text: "Usage"; above: Tokens.groupGap; visible: !!page.camera.usage }
    SettingsGroup {
        visible: !!page.camera.usage
        SettingsRow {
            title: "Processor"
            value: `${Math.round(page.camera.usage?.cpu ?? 0)}% of one core`
            valueNum: true
        }
        SettingsRow {
            title: "Memory"
            value: `${Math.round(page.camera.usage?.memory_mb ?? 0)} MB`
            valueNum: true
        }
        SettingsRow {
            visible: page.camera.usage?.watts !== null && page.camera.usage?.watts !== undefined
            title: "Laptop power"
            value: `${(page.camera.usage?.watts ?? 0).toFixed(1)} W`
            valueNum: true
        }
    }
    PageNote {
        topPadding: Tokens.pad
        visible: !!page.camera.usage
        text: "Noise reduction runs on the processor. The rest of your look runs on the graphics chip and adds no processor time you can measure."
    }
}
