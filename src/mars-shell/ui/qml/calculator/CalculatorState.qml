pragma ComponentBehavior: Bound
import QtQuick
import QtCore

Settings {
    property bool scientific: false
    property int angle: 0
    property int numberFormat: 0
    property int windowWidth: Tokens.calculatorWidth
    property int windowHeight: Tokens.calculatorHeight

    location: `${StandardPaths.writableLocation(StandardPaths.GenericStateLocation)}/mars/calculator/state.conf`
}
