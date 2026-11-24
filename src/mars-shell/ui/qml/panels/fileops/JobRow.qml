pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property var job

    readonly property var glyphs: ({
        move: Tokens.glyphMoveFile, restore: Tokens.glyphMoveFile, link: Tokens.glyphLink,
        trash: Tokens.glyphDelete, delete: Tokens.glyphDelete, purge: Tokens.glyphDelete, empty: Tokens.glyphDelete
    })
    readonly property var waits: ({
        queued: "Waiting for another job on these drives", scanning: "Counting…", paused: "Paused",
        asking: "Waiting for your answer", stalled: "Not moving: the drive stopped answering",
        flushing: "Finishing writing to the drive"
    })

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
        const into = job.into && job.kind !== "trash" ? ` to “${Format.nameIn(job.into)}”` : ""
        const from = job.from ? ` from “${Format.nameIn(job.from)}”` : ""
        return verb + into + from
    }

    size: "tall"
    lead: glyphs[job.kind] ?? Tokens.glyphCopy
    titleElide: Text.ElideMiddle
    title: job.source_count === 1 ? Format.nameIn(job.sources[0]) : job.source_count === 0 ? Format.nameIn(job.into) : Format.count(job.source_count, "item", "items")
    sub: route()
    below: progress
    trail: cancel

    Component {
        id: progress
        Column {
            spacing: Tokens.small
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
        id: cancel
        Button {
            kind: "icon"
            glyph: Tokens.glyphClose
            onClicked: Core.call("fileops.cancel", { job: row.job.id }, Core.logged("fileops.cancel"))
        }
    }
}
