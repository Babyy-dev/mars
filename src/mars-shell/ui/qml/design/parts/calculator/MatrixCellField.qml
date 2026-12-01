pragma ComponentBehavior: Bound
import QtQuick

Field {
    id: cell

    readonly property bool caretAtStart: cell.input.cursorPosition === 0 && cell.input.selectedText === ""
    readonly property bool caretAtEnd: cell.input.cursorPosition === cell.input.length && cell.input.selectedText === ""

    implicitWidth: Tokens.calculatorMatrixCell
    textAlign: 0.5
    textSize: Tokens.title
}
