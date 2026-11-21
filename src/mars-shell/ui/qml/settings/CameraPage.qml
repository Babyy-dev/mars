pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    readonly property var camera: cameraTopic.data
    readonly property var presets: camera.presets ?? []
    readonly property var ranges: camera.ranges ?? ({})
    readonly property var values: camera.values ?? ({})
    readonly property string preset: camera.preset ?? ""
    readonly property bool known: camera.ranges !== undefined
    readonly property bool ownChosen: presets.some(entry => entry.own && entry.name === preset)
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
    property var held: ({})
    property var unsent: ({})
    property bool sending: false
    property string error

    function failure(reply: var): string {
        return reply.msg ?? reply.code ?? ""
    }
    function call(verb: string, args: var, settled: var): void {
        error = ""
        Core.call(verb, args, (ok, reply) => {
            settled()
            if (!ok)
                page.error = page.failure(reply)
        })
    }
    function slide(key: string, value: real): void {
        const change = {}
        change[key] = value
        held = Object.assign({}, held, change)
        unsent = Object.assign(unsent, change)
        if (!sending)
            sendValues()
    }
    function sendValues(): void {
        const values = unsent
        unsent = {}
        sending = true
        error = ""
        Core.call("camera.set", { values: values }, (ok, reply) => {
            page.sending = false
            if (!ok)
                page.error = page.failure(reply)
            if (Object.keys(page.unsent).length > 0)
                page.sendValues()
            else
                page.held = {}
        })
    }
    function snapped(key: string, value: real): real {
        const step = ranges[key]?.step ?? 1
        return Math.round(value / step) * step
    }
    function shown(key: string, value: real): string {
        const whole = Math.round(value)
        if (percentKeys.includes(key))
            return `${whole}%`
        if (offAtZeroKeys.includes(key))
            return whole === 0 ? "Off" : `${whole}`
        return whole > 0 ? `+${whole}` : whole < 0 ? `−${-whole}` : "0"
    }
    function listed(names: list<string>): string {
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
    function forget(item: Item): void {
        const name = preset
        menu.under(item, [["Forget", () => page.call("camera.forget", { name: name }, () => {}), "danger"]], `Forget “${name}”?`)
    }
    function arrange(from: int, to: int): void {
        const names = presets.map(entry => entry.name)
        const moved = names.splice(from, 1)[0]
        names.splice(to, 0, moved)
        const args = { preset: moved }
        if (to + 1 < names.length)
            args.before = names[to + 1]
        call("camera.arrange", args, () => {})
    }

    Topic { id: cameraTopic; name: "camera" }
    Menu { id: menu }

    InlineEdit {
        id: nameEdit
        row: saveRow
        commit: text => {
            const name = text.trim()
            if (name === "")
                return "Give it a name."
            page.error = ""
            Core.call("camera.save", { name: name }, (ok, reply) => nameEdit.resolve(ok ? "" : page.failure(reply)))
            return null
        }
        onFailed: why => page.error = why
    }

    component ValueRow: SliderRow {
        id: valueRow
        required property string modelData
        readonly property var range: page.ranges[modelData] ?? ({})
        title: page.labels[modelData][0]
        sub: page.labels[modelData][1]
        from: range.min ?? 0
        to: range.max ?? 1
        step: range.step ?? 1
        position: page.held[modelData] ?? page.values[modelData] ?? range.neutral ?? 0
        value: page.shown(modelData, dragging ? page.snapped(modelData, shownPosition) : position)
        onSlid: share => page.slide(valueRow.modelData, page.snapped(valueRow.modelData, share))
    }

    VideoCompare {
        id: preview
        width: Math.min(page.contentWidth, Math.round(page.height * Tokens.previewShare * Tokens.cameraAspect))
        height: Math.round(width / Tokens.cameraAspect)
        x: page.inset + Math.round((page.contentWidth - width) / 2)
        y: Tokens.settingsPaneX
        source: "camera"
        before: "Camera"
        after: "With your look"
    }

    Txt {
        id: statusLine
        x: page.inset + Tokens.pad
        y: preview.y + preview.height
        width: page.contentWidth - 2 * Tokens.pad
        topPadding: Tokens.pad
        role: page.error !== "" ? "error" : "sub"
        wrapMode: Text.Wrap
        horizontalAlignment: Text.AlignHCenter
        text: page.error !== "" ? page.error : page.status()
    }
    FadeEdges {
        y: statusLine.y + statusLine.height
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        ScrollBox {
            anchors.fill: parent
            maxHeight: height
            visible: page.known

            Gap {}
            SettingsGroup {
                x: page.inset
                width: page.contentWidth
                SettingsRow {
                    title: "Preset"
                    sub: page.camera.edited ? `Edited from ${page.preset}. Pick it again to go back.` : ""
                    below: Component {
                        PillRow {
                            id: presetPills
                            choices: page.presets.map(entry => ({ key: entry.name, name: entry.name }))
                            chosen: page.preset !== "" ? page.preset : null
                            reorderable: true
                            onPicked: name => page.call("camera.preset", { name: name }, () => presetPills.held = undefined)
                            onMoved: (from, to) => page.arrange(from, to)
                        }
                    }
                }
                SettingsRow {
                    id: saveRow
                    title: "Save as Preset…"
                    titleColor: Theme.accent
                    clickable: !editing
                    onClicked: nameEdit.begin("")
                }
                SettingsRow {
                    id: forgetRow
                    visible: page.ownChosen
                    title: `Forget “${page.preset}”`
                    titleColor: Theme.red
                    clickable: true
                    onClicked: page.forget(forgetRow)
                }
            }
            Gap {}
            SettingsGroup {
                x: page.inset
                width: page.contentWidth
                SettingsRow {
                    title: "Frame rate"
                    sub: "Fewer frames let each one take in more light. Saves little power."
                    below: Component {
                        PillRow {
                            id: fpsPills
                            choices: (page.camera.fps_choices ?? []).map(fps => ({ key: fps, name: page.fpsNames[fps] ?? `${fps} fps` }))
                            chosen: page.camera.fps ?? null
                            onPicked: fps => page.call("camera.set", { fps: fps }, () => fpsPills.held = undefined)
                        }
                    }
                }
            }

            Header { x: page.inset; width: page.contentWidth; text: "Camera"; above: Tokens.groupGap }
            SettingsGroup {
                x: page.inset
                width: page.contentWidth
                SettingsRow {
                    title: "Mirror"
                    sub: "Flips the picture left to right, for every app"
                    trail: Component {
                        Switch {
                            id: mirrorSwitch
                            checked: !!page.camera.mirror
                            onToggled: on => page.call("camera.set", { mirror: on }, () => mirrorSwitch.checked = Qt.binding(() => !!page.camera.mirror))
                        }
                    }
                }
                SettingsRow {
                    title: "Warmth"
                    sub: "Auto follows the room's light. The others settle in a second or two."
                    below: Component {
                        PillRow {
                            id: warmthPills
                            choices: page.warmths
                            chosen: page.warmths.some(entry => entry.key === page.values.warmth) ? page.values.warmth : null
                            onPicked: warmth => page.call("camera.set", { values: { warmth: warmth } }, () => warmthPills.held = undefined)
                        }
                    }
                }
                Repeater {
                    model: page.cameraKeys
                    ValueRow {}
                }
            }

            Header { x: page.inset; width: page.contentWidth; text: "Look"; above: Tokens.groupGap }
            SettingsGroup {
                x: page.inset
                width: page.contentWidth
                Repeater {
                    model: page.lookKeys
                    ValueRow {}
                }
            }

            Header { x: page.inset; width: page.contentWidth; text: "Usage"; above: Tokens.groupGap; visible: !!page.camera.usage }
            SettingsGroup {
                x: page.inset
                width: page.contentWidth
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
            Txt {
                x: page.inset + Tokens.pad
                width: page.contentWidth - 2 * Tokens.pad
                topPadding: Tokens.pad
                visible: !!page.camera.usage
                role: "sub"
                wrapMode: Text.Wrap
                text: "Noise reduction runs on the processor. The rest of your look runs on the graphics chip and adds no processor time you can measure."
            }
            Gap { height: Tokens.settingsPaneBottom }
        }
    }
}
