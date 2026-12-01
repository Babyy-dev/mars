pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

Item {
    id: grid

    required property Keypad keypad
    required property keyBlock block
    readonly property int gap: Tokens.relatedGap
    readonly property real cellWidth: (width - (block.columns - 1) * gap) / block.columns
    readonly property real cellHeight: (height - (block.rows - 1) * gap) / block.rows
    readonly property bool shifted: keypad.shift !== Keypad.Off

    implicitHeight: block.rows * Tokens.calculatorFunctionRow + (block.rows - 1) * gap

    Repeater {
        model: grid.block.keys

        PadKey {
            id: padKey
            required property key modelData
            required property int index

            objectName: modelData.name
            x: (index % grid.block.columns) * (grid.cellWidth + grid.gap)
            y: Math.floor(index / grid.block.columns) * (grid.cellHeight + grid.gap)
            width: grid.cellWidth
            height: grid.cellHeight
            kind: modelData.kind
            text: modelData.label
            second: grid.keypad.secondsShown ? modelData.secondLabel : ""
            secondLine: grid.keypad.secondsShown
            more: modelData.more
            shifted: grid.shifted
            on: modelData.isShift && grid.shifted
            locked: modelData.isShift && grid.keypad.shift === Keypad.Locked
            lit: grid.keypad.lit.indexOf(modelData.name) >= 0
            onActivated: grid.keypad.strike(padKey.modelData, false)
            onHeld: grid.keypad.strike(padKey.modelData, true)
        }
    }
}
