pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property var job
    property string answering: ""
    property string refusal: ""

    readonly property bool over: !!job.ended
    readonly property list<string> outcome: job.outcome ?? []
    readonly property list<var> problems: job.problems ?? []
    readonly property int problemsShown: 3
    readonly property int problemsLeft: Math.max(0, problems.length - problemsShown) + (job.problems_more ?? 0)

    readonly property var glyphs: ({
        move: Tokens.glyphMoveFile, restore: Tokens.glyphMoveFile, link: Tokens.glyphLink,
        trash: Tokens.glyphDelete, delete: Tokens.glyphDelete, purge: Tokens.glyphDelete, empty: Tokens.glyphDelete
    })
    readonly property var waits: ({
        queued: "Waiting for another job on these drives", scanning: "Counting…", paused: "Paused",
        asking: "Waiting for your answer", stalled: "Not moving: the drive stopped answering",
        flushing: "Finishing writing to the drive"
    })
    readonly property var faces: ({
        pause: { glyph: Tokens.glyphPause, name: "Pause" },
        resume: { glyph: Tokens.glyphPlay, name: "Resume" },
        cancel: { glyph: Tokens.glyphClose, name: "Stop" },
        dismiss: { glyph: Tokens.glyphClose, name: "Dismiss" },
        discard: { glyph: Tokens.glyphClose, name: "Discard" },
        start_now: { glyph: "", name: "Start Now" },
        retry: { glyph: "", name: "Try Again" },
        continue: { glyph: "", name: "Continue" }
    })
    readonly property list<string> answeredFirst: ["retry", "continue"]

    function amount(): string {
        if (job.bytes_total)
            return Format.bytesOf(job.bytes_done, job.bytes_total)
        if (job.items_total)
            return `${Format.number(job.items_done)} of ${Format.count(job.items_total, "item", "items")}`
        return ""
    }
    function progressText(): string {
        const waiting = waits[job.phase] ?? ""
        const left = job.eta !== null && job.eta !== undefined ? Format.timeLeft(job.eta) : ""
        return [amount(), waiting !== "" ? waiting : left].filter(part => part !== "").join(" · ")
    }
    function route(): string {
        const verb = Format.jobVerb(job.kind)
        if (job.kind === "archive_edit")
            return `${verb} “${Format.nameIn(job.into)}”`
        if (job.kind === "compress")
            return `${verb} in “${Format.nameIn(job.from)}”`
        const into = job.into && job.kind !== "trash" ? ` to “${Format.nameIn(job.into)}”` : ""
        const from = job.from ? ` from “${Format.nameIn(job.from)}”` : ""
        return verb + into + from
    }
    function act(verb: string): void {
        refusal = ""
        if (!answeredFirst.includes(verb)) {
            Core.call(`fileops.${verb}`, { job: job.id }, Core.logged(`fileops.${verb}`))
            return
        }
        answering = verb
        Core.call(`fileops.${verb}`, { job: job.id }, (ok, reply) => {
            row.answering = ""
            if (!ok)
                row.refusal = Format.failure(reply)
        })
    }

    size: "tall"
    lead: glyphs[job.kind] ?? Tokens.glyphCopy
    titleElide: Text.ElideMiddle
    title: job.source_count === 1 ? Format.nameIn(job.sources[0]) : job.source_count === 0 ? Format.nameIn(job.into) : Format.count(job.source_count, "item", "items")
    sub: refusal !== "" ? refusal : over ? outcome.join(" · ") : route()
    subTone: refusal !== "" || job.phase === "failed" ? "danger" : over ? "attention" : ""
    below: over ? (problems.length > 0 ? problemList : null) : progress
    trail: jobActions

    Component {
        id: progress
        Column {
            spacing: Tokens.relatedGap
            ProgressLine {
                width: parent.width
                progress: row.job.fraction ?? 0
            }
            Txt {
                width: parent.width
                role: "meta"
                num: true
                elide: Text.ElideRight
                text: row.progressText()
            }
        }
    }
    Component {
        id: problemList
        Column {
            id: problemColumn
            Repeater {
                model: row.problems.slice(0, row.problemsShown)
                Txt {
                    required property var modelData
                    width: problemColumn.width
                    role: "meta"
                    elide: Text.ElideMiddle
                    text: `“${Format.nameIn(modelData.path)}”: ${modelData.msg}`
                }
            }
            Txt {
                visible: row.problemsLeft > 0
                width: problemColumn.width
                role: "meta"
                text: `and ${Format.number(row.problemsLeft)} more`
            }
        }
    }
    Component {
        id: jobActions
        Row {
            id: actionRow
            spacing: Tokens.relatedGap
            Repeater {
                model: row.job.actions ?? []
                Button {
                    required property string modelData
                    readonly property var face: row.faces[modelData] ?? { glyph: "", name: modelData }
                    anchors.verticalCenter: actionRow.verticalCenter
                    kind: face.glyph !== "" ? "icon" : "plain"
                    filled: face.glyph === ""
                    glyph: face.glyph
                    text: face.glyph !== "" ? "" : face.name
                    enabled: row.answering === ""
                    Accessible.name: face.name
                    onClicked: row.act(modelData)
                }
            }
        }
    }
}
