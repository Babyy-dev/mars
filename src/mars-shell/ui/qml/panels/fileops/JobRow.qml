pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property var job

    readonly property var verbs: ({
        copy: "Copying", move: "Moving", duplicate: "Duplicating", link: "Linking",
        trash: "Moving to Trash", delete: "Deleting", undo: "Undoing", restore: "Putting back",
        purge: "Deleting", empty: "Emptying the Trash", permissions: "Changing permissions",
        archive_edit: "Updating"
    })
    readonly property var glyphs: ({
        move: Tokens.glyphMoveFile, restore: Tokens.glyphMoveFile, link: Tokens.glyphLink,
        trash: Tokens.glyphDelete, delete: Tokens.glyphDelete, purge: Tokens.glyphDelete, empty: Tokens.glyphDelete
    })
    readonly property var waits: ({
        queued: "Waiting for another job on these drives", scanning: "Counting…", paused: "Paused",
        asking: "Waiting for your answer", stalled: "Not moving: the drive stopped answering",
        flushing: "Finishing writing to the drive"
    })

    function nameOf(path: var): string { return path ? Format.baseName(path) || path : "" }
    function amount(): string {
        if (job.bytes_total)
            return Format.bytesOf(job.bytes_done, job.bytes_total)
        if (job.items_total)
            return `${job.items_done} of ${job.items_total} items`
        return ""
    }
    function progressText(): string {
        const waiting = waits[job.phase] ?? ""
        const left = job.eta !== null && job.eta !== undefined ? Format.timeLeft(job.eta) : ""
        return [amount(), waiting !== "" ? waiting : left].filter(part => part !== "").join(" · ")
    }
    function route(): string {
        const verb = verbs[job.kind] ?? "Copying"
        if (job.kind === "archive_edit")
            return `${verb} “${nameOf(job.into)}”`
        const from = job.from ? ` from “${nameOf(job.from)}”` : ""
        const into = job.into && job.kind !== "trash" ? ` to “${nameOf(job.into)}”` : ""
        return verb + from + into
    }

    size: "tall"
    lead: glyphs[job.kind] ?? Tokens.glyphCopy
    title: job.source_count === 1 ? nameOf(job.sources[0]) : job.source_count === 0 ? nameOf(job.into) : `${job.source_count} items`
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
