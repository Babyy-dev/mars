pragma ComponentBehavior: Bound
import QtQuick

Item {
    readonly property color ink: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
    readonly property string family: Tokens.fontText
    readonly property real pixelSize: Math.round(Tokens.title * TextZoom.factor)

    implicitHeight: Tokens.calculatorEchoHeight
}
