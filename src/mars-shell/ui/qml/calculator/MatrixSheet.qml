pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

WindowDialog {
    id: sheet

    required property real room
    property string editing
    property string saving
    property string problem
    readonly property real inset: Tokens.settingsCardPad + Tokens.pad
    readonly property real cellWidth: Math.min(Tokens.calculatorMatrixCell,
                                               (cardWidth - (draft.columns - 1) * Tokens.calculatorMatrixCellGap) / draft.columns)
    signal saveAsked(string name, string expression)
    signal insertAsked(string name)

    title: editing !== "" ? `Matrix ${editing}` : "New matrix"
    cardWidth: Math.min(Tokens.windowDialogWidth, room - 2 * inset - 2 * Tokens.pad)

    function openNew(name: string): void {
        editing = ""
        draft.clear()
        start(name)
    }
    function openFor(name: string, rows: int, columns: int, values: list<string>): void {
        editing = name
        draft.reset(rows, columns, values)
        start(name)
    }
    function start(name: string): void {
        nameField.setText(name)
        saving = ""
        problem = ""
        open()
        focusCursor()
    }
    function focusCursor(): void {
        const cell = cells.itemAt(draft.cursor) as MatrixCellField
        if (!cell || cell.focused)
            return
        cell.focusField()
        cell.selectAll()
    }
    function save(): void {
        const name = nameField.text.trim()
        if (name === "" || draft.expression === "") {
            refuse(name === "" ? "Give it a name" : "Fill in a cell first")
            return
        }
        saving = name
        saveAsked(name, draft.expression)
    }
    function refuse(reason: string): void {
        saving = ""
        problem = reason
        shake()
    }

    MatrixDraft {
        id: draft
        onCursorChanged: sheet.focusCursor()
        onFinished: sheet.save()
    }

    Row {
        width: sheet.cardWidth
        spacing: Tokens.controlGap

        Field {
            id: nameField
            kind: "inline"
            width: sheet.cardWidth - shape.width - Tokens.controlGap
            placeholder: "Name"
            error: sheet.problem !== ""
            onEdited: sheet.problem = ""
            onAccepted: sheet.save()
        }
        Txt {
            id: shape
            anchors.verticalCenter: parent.verticalCenter
            role: "sub"
            num: true
            text: `${draft.rows} × ${draft.columns}`
        }
    }

    Grid {
        columns: draft.columns
        spacing: Tokens.calculatorMatrixCellGap

        Repeater {
            id: cells
            model: draft.rows * draft.columns

            MatrixCellField {
                id: cell
                required property int index
                width: sheet.cellWidth
                text: draft.cells[cell.index] ?? ""
                onEdited: typed => {
                    sheet.problem = ""
                    draft.write(cell.index, typed)
                }
                onFocusedChanged: if (cell.focused) draft.place(cell.index)
                onKeyPressed: event => event.accepted = draft.typed(event.key, event.modifiers, cell.caretAtStart, cell.caretAtEnd)
            }
        }
    }

    Txt {
        width: sheet.cardWidth
        role: sheet.problem !== "" ? "danger" : "caption"
        wrapMode: Text.Wrap
        text: sheet.problem !== "" ? sheet.problem : "Tab: next cell, widening the first row · Enter: new row, twice to save"
    }

    leading: Button {
        visible: sheet.editing !== ""
        text: `Insert ${sheet.editing}`
        onClicked: sheet.insertAsked(sheet.editing)
    }

    buttons: [
        Button {
            text: "Cancel"
            onClicked: sheet.dismiss()
        },
        Button {
            kind: "primary"
            readonly property string typedName: nameField.text.trim()
            text: typedName === "" || typedName === sheet.editing ? "Save" : `Save as ${typedName}`
            enabled: sheet.saving === ""
            onClicked: sheet.save()
        }
    ]
}
