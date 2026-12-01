pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

Item {
    id: board

    required property Keypad keypad
    required property History history
    readonly property int arrangement: keypad.arrangement
    readonly property bool scientific: keypad.scientific
    readonly property int gap: Tokens.calculatorBlockGap
    readonly property real historyWidth: Math.min(width * Tokens.calculatorHistoryShare, Tokens.calculatorHistoryMost)
    readonly property bool historyBeside: arrangement === Keypad.FullBoard || (arrangement === Keypad.SideBySide && !scientific)

    function fadeIn(): void { settle.play() }
    function keyNamed(name: string): Item { return keyWithin(board, name) }
    function keyWithin(item: Item, name: string): Item {
        if (item.objectName === name)
            return item
        for (let index = 0; index < item.children.length; ++index) {
            const found = keyWithin(item.children[index], name)
            if (found)
                return found
        }
        return null
    }

    function shownKeys(): Component {
        if (arrangement === Keypad.Stacked)
            return stacked
        if (!scientific)
            return simpleBeside
        return arrangement === Keypad.SideBySide ? scientificSide : scientificBoard
    }

    Settle {
        id: settle
        rises: false
        width: board.width
        height: board.height

        Loader {
            width: board.width
            height: board.height
            sourceComponent: board.shownKeys()
        }
    }

    Component {
        id: stacked
        KeyStack { keypad: board.keypad }
    }

    Component {
        id: simpleBeside
        Item {
            id: beside
            HistoryColumn {
                leading: true
                history: board.history
                width: board.historyWidth
                height: beside.height
            }
            KeyStack {
                x: board.historyWidth + board.gap
                width: beside.width - x
                height: beside.height
                keypad: board.keypad
            }
        }
    }

    Component {
        id: scientificSide
        Item {
            id: side
            KeyGrid {
                id: functions
                width: (side.width - board.gap) * Tokens.calculatorSideFunctionShare
                height: side.height
                keypad: board.keypad
                block: board.keypad.functions
            }
            KeyGrid {
                x: functions.width + board.gap
                width: side.width - x
                height: side.height
                keypad: board.keypad
                block: board.keypad.pad
            }
        }
    }

    Component {
        id: scientificBoard
        Item {
            id: full
            readonly property real keysWidth: full.width - board.historyWidth - 2 * board.gap
            BoardGroups {
                id: groups
                width: full.keysWidth * Tokens.calculatorBoardGroupShare
                height: full.height
                keypad: board.keypad
            }
            KeyGrid {
                id: pad
                x: groups.width + board.gap
                width: full.keysWidth - groups.width
                height: full.height
                keypad: board.keypad
                block: board.keypad.pad
            }
            HistoryColumn {
                history: board.history
                x: pad.x + pad.width + board.gap
                width: board.historyWidth
                height: full.height
            }
        }
    }
}
