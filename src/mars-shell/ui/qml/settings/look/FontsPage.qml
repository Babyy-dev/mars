pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var catalog: catalogTopic.data
    readonly property var fonts: fontsTopic.data
    readonly property var textSize: fonts.size ?? ({})
    readonly property var sizeSteps: textSize.steps ?? []

    function sizeStepAt(factor: real): int {
        const at = sizeSteps.findIndex(step => step.factor === factor)
        return at < 0 ? sizeSteps.findIndex(step => step.factor === 1) : at
    }

    Topic { id: catalogTopic; name: "fonts.catalog" }
    Topic { id: fontsTopic; name: "fonts" }

    component FontGroup: SettingsGroup {
        id: group

        required property string kind
        required property string sample
        required property string fileFace
        readonly property var entries: page.catalog[kind] ?? []
        readonly property var applied: page.fonts[kind] ?? ({})
        readonly property string appliedId: applied.id ?? ""
        readonly property string shownId: fontPick.shown
        readonly property bool elsewhereBusy: page.fonts.busy === kind && !fontPick.holding && !fileChoice.running

        function pick(id: string): void {
            if (fileChoice.running)
                return
            fontPick.choose(id, (font, done) => page.run("fonts.set", { kind: group.kind, id: font }, done))
        }
        function chooseFile(): void {
            if (fontPick.holding)
                return
            fileChoice.run("", done => page.run("fonts.choose", { kind: group.kind }, done))
        }

        HeldPick { id: fontPick; inEffect: group.appliedId; oneAtATime: true }
        InFlight { id: fileChoice }

        Repeater {
            model: group.entries
            FontRow {
                id: entry
                required property var modelData
                required property int index
                family: modelData.family
                preview: modelData.preview ?? ""
                sub: group.sample
                value: index === 0 ? "Default" : ""
                near: entryNear.near
                check: group.shownId === modelData.id
                applying: fontPick.holds(modelData.id)
                onClicked: group.pick(modelData.id)
                NearView {
                    id: entryNear
                    box: page.scroller
                    item: entry
                    ahead: Tokens.fontSeenAhead
                }
            }
        }
        FontRow {
            readonly property bool inUse: group.shownId === "file"
            family: inUse ? group.applied.family ?? "" : "Use a font file…"
            face: inUse ? group.fileFace : ""
            preview: ""
            sub: inUse ? group.sample : ".ttf or .otf"
            value: inUse ? "Change" : ""
            near: false
            check: inUse
            applying: fileChoice.running && page.fonts.busy === group.kind
            onClicked: group.chooseFile()
        }
    }

    SettingsGroup {
        visible: page.sizeSteps.length > 0
        SliderRow {
            id: sizeRow
            title: "Text size"
            sub: "Browsers and some apps grow as whole windows. To make everything bigger, use Arrangement > Size."
            valueNum: false
            from: 0
            to: Math.max(1, page.sizeSteps.length - 1)
            step: 1
            marks: page.sizeSteps.map((_, index) => [index, ""])
            position: page.sizeStepAt(page.textSize.factor ?? 1)
            value: page.sizeSteps[sizeRow.snappedValue]?.name ?? ""
            preview: at => Core.send("fonts.size.preview", { factor: page.sizeSteps[at].factor })
            settle: (at, done) => page.run("fonts.size", { factor: page.sizeSteps[at].factor }, done)
        }
    }
    Header { text: "Text"; above: Tokens.groupGap; busy: textGroup.elsewhereBusy }
    FontGroup {
        id: textGroup
        kind: "text"
        sample: "Lunch moved to 12:30, so meet me by the window."
        fileFace: Tokens.fontText
    }
    Header { text: "Code"; above: Tokens.groupGap; busy: codeGroup.elsewhereBusy }
    FontGroup {
        id: codeGroup
        kind: "code"
        sample: "\u{E0A0} main  if (count >= 10) return items[0];"
        fileFace: Tokens.fontMono
    }
}
