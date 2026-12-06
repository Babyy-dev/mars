pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: settings

    required property RenameMany dialog
    required property real inset
    readonly property var entry: dialog.pieceShown
    readonly property string kind: entry.piece ?? ""
    readonly property real inner: width - 2 * inset
    readonly property real boxWidth: (inner - 2 * Tokens.controlGap) / 3
    readonly property bool dated: kind === "taken" || kind === "modified"
    readonly property bool detail: ["camera", "picture_size", "artist", "album", "title", "track"].indexOf(kind) >= 0
    readonly property var numberDefaults: dialog.freshPiece("number")

    component NumberBox: Column {
        id: box
        property string name
        property var given
        property int fallback
        property IntValidator accepts: IntValidator {}
        readonly property Field input: typed
        signal entered(int number)
        signal finished()
        spacing: Tokens.controlGap
        Txt {
            role: "sub"
            text: box.name
        }
        Field {
            id: typed
            width: box.width
            placeholder: box.name
            validator: box.accepts
            Component.onCompleted: setText(String(box.given ?? box.fallback))
            onEdited: text => {
                const number = parseInt(text, 10)
                box.entered(isNaN(number) ? box.fallback : Math.min(Math.max(number, box.accepts.bottom), box.accepts.top))
            }
            onAccepted: box.finished()
        }
    }

    function focusFirst(): void {
        if (kind === "name")
            find.focusField()
        else if (kind === "number")
            start.input.focusField()
    }
    function undatedWords(): string {
        const total = dialog.itemCount
        const undated = total - (dialog.having.taken ?? total)
        return undated > 0 ? `${Format.number(undated)} of ${Format.number(total)} have no date taken and use date modified.` : ""
    }
    function folderWords(): string {
        const example = dialog.examples.folder ?? ""
        return example !== "" ? `The folder each item is in, like “${example}”.` : "The folder each item is in."
    }
    function detailWords(): string {
        const having = dialog.having[kind] ?? 0
        if (having === 0)
            return "None of these have one."
        const example = dialog.examples[kind] ?? ""
        if (having >= dialog.itemCount)
            return `All of them have one (${example}).`
        return `${Format.number(having)} of ${Format.number(dialog.itemCount)} have one (${example}). The others leave it out, with the space beside it.`
    }

    width: Tokens.explorerRenamePieceWidth
    spacing: Tokens.fieldGap
    Component.onCompleted: Qt.callLater(settings.focusFirst)

    Txt {
        x: settings.inset
        width: settings.inner
        role: "strong"
        elide: Text.ElideRight
        text: settings.dialog.labels[settings.kind] ?? ""
    }

    Row {
        visible: settings.kind === "number"
        x: settings.inset
        spacing: Tokens.controlGap
        NumberBox {
            id: start
            width: settings.boxWidth
            name: "Start"
            given: settings.entry.start
            fallback: settings.numberDefaults.start
            onEntered: number => settings.dialog.setPiece("start", number)
            onFinished: settings.dialog.closePiece()
        }
        NumberBox {
            width: settings.boxWidth
            name: "Step"
            given: settings.entry.step
            fallback: settings.numberDefaults.step
            onEntered: number => settings.dialog.setPiece("step", number)
            onFinished: settings.dialog.closePiece()
        }
        NumberBox {
            width: settings.boxWidth
            name: "Digits"
            given: settings.entry.digits
            fallback: settings.numberDefaults.digits
            accepts: IntValidator { bottom: 1; top: 9 }
            onEntered: number => settings.dialog.setPiece("digits", number)
            onFinished: settings.dialog.closePiece()
        }
    }
    CheckLine {
        visible: settings.kind === "number" && settings.dialog.inside
        x: settings.inset
        width: settings.inner
        text: "Restart numbers in each folder"
        chosen: settings.dialog.perFolder
        onToggled: settings.dialog.setPerFolder(!settings.dialog.perFolder)
    }
    Txt {
        visible: settings.kind === "number"
        x: settings.inset
        width: settings.inner
        role: "sub"
        wrapMode: Text.Wrap
        text: "Counts in the window’s order."
    }

    Row {
        visible: settings.dated
        x: settings.inset
        spacing: Tokens.gap
        Txt {
            anchors.verticalCenter: parent.verticalCenter
            role: "sub"
            text: "Looks like"
        }
        Button {
            id: looks
            anchors.verticalCenter: parent.verticalCenter
            filled: true
            glyph: Tokens.glyphDown
            text: settings.dialog.formats.find(format => format.key === settings.entry.format)?.name ?? ""
            onClicked: settings.dialog.askFormat(looks)
        }
    }
    Txt {
        visible: settings.kind === "taken" && text !== ""
        x: settings.inset
        width: settings.inner
        role: "sub"
        wrapMode: Text.Wrap
        text: settings.undatedWords()
    }

    Field {
        id: find
        visible: settings.kind === "name"
        x: settings.inset
        width: settings.inner
        placeholder: "Find"
        Component.onCompleted: setText(settings.entry.find ?? "")
        onEdited: text => settings.dialog.setPiece("find", text)
        onAccepted: settings.dialog.closePiece()
    }
    Field {
        visible: settings.kind === "name"
        x: settings.inset
        width: settings.inner
        placeholder: "Replace with"
        Component.onCompleted: setText(settings.entry.replace ?? "")
        onEdited: text => settings.dialog.setPiece("replace", text)
        onAccepted: settings.dialog.closePiece()
    }
    Flow {
        visible: settings.kind === "name"
        x: settings.inset
        width: settings.inner
        spacing: Tokens.controlGap
        CheckLine {
            text: "Match case"
            chosen: settings.entry.match_case === true
            onToggled: settings.dialog.setPiece("match_case", settings.entry.match_case !== true)
        }
        CheckLine {
            text: "Every match"
            chosen: settings.entry.every !== false
            onToggled: settings.dialog.setPiece("every", settings.entry.every === false)
        }
        CheckLine {
            text: "Pattern (.*)"
            chosen: settings.entry.regex === true
            onToggled: settings.dialog.setPiece("regex", settings.entry.regex !== true)
        }
    }
    Txt {
        visible: settings.kind === "name" && settings.dialog.error !== ""
        x: settings.inset
        width: settings.inner
        role: "danger"
        wrapMode: Text.Wrap
        text: settings.dialog.error
    }
    Txt {
        visible: settings.kind === "name"
        x: settings.inset
        width: settings.inner
        role: "sub"
        wrapMode: Text.Wrap
        text: "Changes the old name before it goes in."
    }

    Txt {
        visible: settings.kind === "folder"
        x: settings.inset
        width: settings.inner
        role: "sub"
        wrapMode: Text.Wrap
        text: settings.folderWords()
    }
    Txt {
        visible: settings.detail
        x: settings.inset
        width: settings.inner
        role: "sub"
        wrapMode: Text.Wrap
        text: settings.detailWords()
    }
}
