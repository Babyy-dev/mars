pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

Item {
    id: stack

    required property Keypad keypad
    readonly property int gap: Tokens.relatedGap
    readonly property int functionRows: keypad.functions.rows
    readonly property int allRows: functionRows + keypad.pad.rows
    readonly property real sharedRow: (height - (allRows - 1) * gap) / allRows
    readonly property real functionRow: Math.min(Tokens.calculatorFunctionRow, sharedRow)

    KeyGrid {
        id: functions
        width: stack.width
        height: stack.functionRows * stack.functionRow + (stack.functionRows - 1) * stack.gap
        keypad: stack.keypad
        block: stack.keypad.functions
    }

    KeyGrid {
        y: functions.height + stack.gap
        width: stack.width
        height: stack.height - y
        keypad: stack.keypad
        block: stack.keypad.pad
    }
}
