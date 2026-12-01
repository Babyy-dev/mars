pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: choice

    property string letter
    property bool taken: false
    signal picked()

    implicitWidth: Tokens.calculatorLetterSize
    implicitHeight: Tokens.calculatorLetterSize
    Accessible.role: Accessible.Button
    Accessible.name: taken ? `Replace ${letter}` : letter
    Accessible.onPressAction: choice.picked()

    Tint {
        width: choice.width
        height: choice.height
        radius: Tokens.small
        level: hover.hovered ? Tokens.hoverBare : 0
        firm: tap.pressed ? Tokens.selected : 0
    }

    Txt {
        anchors.centerIn: parent
        size: Tokens.headline
        font.italic: true
        text: choice.letter
        color: choice.taken ? Theme.accent : Theme.fg
    }

    RoundedBox {
        visible: choice.taken
        x: (choice.width - width) / 2
        y: choice.height - height - Tokens.calculatorTakenDot
        width: Tokens.calculatorTakenDot
        height: Tokens.calculatorTakenDot
        radius: height / 2
        color: Theme.accent
    }

    TipHover {
        id: hover
        text: choice.taken ? `Replace ${choice.letter}` : ""
    }
    TapHandler {
        id: tap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: choice.picked()
    }
}
