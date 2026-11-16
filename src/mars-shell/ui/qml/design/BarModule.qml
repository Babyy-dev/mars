pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: module

    property string glyph
    property string tooltip
    property bool status: true
    property real padding: status ? 2 : 0
    property int glyphSize: Tokens.secondary
    property color glyphColor: Theme.fg
    property string text
    property bool hasText: false
    property real textGap: 4
    property color textColor: Theme.fg
    property Component icon: null
    property bool hoverTint: true
    readonly property bool hovered: mouse.containsMouse
    readonly property alias nudge: glyphNudge
    property var leftClick: null
    property var middleClick: null
    property var rightClick: null
    property var wheelStep: null
    property var tipText: null
    property bool iconShown: visible

    signal entered()
    signal exited()

    readonly property real statusSlot: 24
    readonly property real changedGlyphPop: 0.72
    readonly property real _textPart: hasText && text !== "" ? textGap + label.implicitWidth : 0
    readonly property real _glyphWidth: icon !== null ? iconLoader.implicitWidth : glyphLabel.implicitWidth
    readonly property real _content: Math.max(status ? statusSlot : 0, _glyphWidth + _textPart)
    implicitWidth: _content + 2 * padding
    implicitHeight: Tokens.barModuleHeight
    width: implicitWidth
    height: implicitHeight

    property string _shown: glyph
    onGlyphChanged: {
        if (_shown !== "" && glyph !== _shown && Window.window && Window.window.visible)
            glyphNudge.pop(changedGlyphPop)
        _shown = glyph
    }

    Rectangle {
        anchors.fill: parent
        radius: Tokens.small
        color: module.hoverTint && module.hovered ? Theme.alpha(Theme.fg, Tokens.hoverBare)
                                                  : Theme.alpha(Theme.fg, 0)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }

    Nudge {
        id: glyphNudge
        x: module.padding
        width: module._content - module._textPart
        height: module.height
        Loader {
            id: iconLoader
            anchors.centerIn: parent
            sourceComponent: module.icon
            active: module.icon !== null
        }
        Glyph {
            id: glyphLabel
            anchors.centerIn: parent
            visible: module.icon === null
            text: module._shown
            color: module.glyphColor
            font.pixelSize: module.glyphSize
        }
    }
    Txt {
        id: label
        x: module.padding + glyphNudge.width + module.textGap
        height: module.height
        visible: module.hasText && module.text !== ""
        text: module.text
        num: true
        color: module.textColor
        font.pixelSize: Tokens.secondary
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
        cursorShape: module.leftClick || module.middleClick || module.rightClick ? Qt.PointingHandCursor : Qt.ArrowCursor
        onEntered: {
            module.entered()
            module.showTip(mouseX, mouseY)
        }
        onPositionChanged: if (Tip.owner === module) Tip.pointer = Qt.point(mouseX, mouseY)
        onExited: {
            Tip.leave(module)
            module.exited()
        }
        onPressed: Tip.leave(module)
        onReleased: mouse => {
            if (!containsMouse)
                return
            const fn = mouse.button === Qt.LeftButton ? module.leftClick
                     : mouse.button === Qt.MiddleButton ? module.middleClick : module.rightClick
            if (fn)
                fn()
        }
        WheelSteps {
            anchors.fill: parent
            enabled: module.wheelStep !== null
            onStepped: by => module.wheelStep(by)
        }
    }

    function showTip(px: real, py: real): void {
        const t = tipText ? tipText() : tooltip
        Tip.hover(module, t, px, py)
    }
    onTooltipChanged: if (Tip.owner === module) showTip(Tip.pointer.x, Tip.pointer.y)
}
