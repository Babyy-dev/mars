pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: compare

    required property string job
    required property FileBrowser browser
    property real mostHeight: 0
    property var picks: ({})

    readonly property Topic clashes: Topic { name: compare.job !== "" ? `fileops.clashes/${compare.job}` : "" }
    readonly property list<var> rows: clashes.list
    readonly property list<var> clashing: rows.filter(row => row.reason === "exists")
    readonly property bool allExisting: clashing.every(row => answerOf(row) !== "replace")
    readonly property bool allIncoming: rows.every(row => answerOf(row) !== "skip")
    readonly property real sideWidth: (width - Tokens.gap) / 2

    function firstAnswer(row: var): string {
        if (row.reason === "bad_name")
            return "keep_both"
        if (row.newer !== "source")
            return "skip"
        return row.replaceable ? "replace" : "keep_both"
    }
    function answerOf(row: var): string { return picks[row.id] ?? firstAnswer(row) }
    function withExisting(row: var, kept: bool): string {
        const now = answerOf(row)
        if (kept)
            return now === "replace" ? "keep_both" : now
        if (!row.replaceable)
            return now === "skip" ? "keep_both" : now
        return "replace"
    }
    function withIncoming(row: var, kept: bool): string {
        if (!kept)
            return "skip"
        return answerOf(row) === "skip" ? "keep_both" : answerOf(row)
    }
    function pick(changes: list<var>): void {
        const next = Object.assign({}, picks)
        for (const [id, answer] of changes)
            next[id] = answer
        picks = next
    }
    function answers(): list<var> { return rows.map(row => [row.id, answerOf(row)]) }
    function summary(): string {
        const count = answer => rows.filter(row => row.reason === "exists" && answerOf(row) === answer).length
        const renamed = rows.filter(row => row.reason === "bad_name" && answerOf(row) !== "skip").length
        const left = rows.filter(row => answerOf(row) === "skip").length
        const parts = [[count("replace"), "replaced"], [count("keep_both"), "kept both"],
                       [renamed, "renamed"], [left, "left out"]]
        return parts.filter(([n]) => n > 0).map(([n, words]) => `${Format.number(n)} ${words}`).join(", ")
    }

    onJobChanged: picks = ({})
    spacing: Tokens.relatedGap

    Row {
        visible: compare.clashing.length > 0
        width: parent.width
        spacing: Tokens.gap
        CheckLine {
            width: compare.sideWidth
            text: "Existing"
            chosen: compare.allExisting
            onToggled: compare.pick(compare.clashing.map(row => [row.id, compare.withExisting(row, !compare.allExisting)]))
        }
        CheckLine {
            width: compare.sideWidth
            text: "Incoming"
            chosen: compare.allIncoming
            onToggled: compare.pick(compare.rows.map(row => [row.id, compare.withIncoming(row, !compare.allIncoming)]))
        }
    }
    ScrollList {
        id: list
        width: parent.width
        height: Math.min(contentHeight, compare.mostHeight)
        model: compare.rows
        delegate: ClashRow {
            required property var modelData
            required property int index
            width: list.width
            sideWidth: compare.sideWidth
            clash: modelData
            answer: compare.answerOf(modelData)
            browser: compare.browser
            onExistingToggled: compare.pick([[modelData.id, compare.withExisting(modelData, answer === "replace")]])
            onIncomingToggled: compare.pick([[modelData.id, compare.withIncoming(modelData, answer === "skip")]])
            onFocusInsideChanged: {
                if (focusInside)
                    list.reveal(index)
            }
        }
    }
    Txt {
        width: parent.width
        role: "sub"
        elide: Text.ElideRight
        text: compare.summary()
    }
}
