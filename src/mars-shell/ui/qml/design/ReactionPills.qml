pragma ComponentBehavior: Bound
import QtQuick

Flow {
    id: pills

    property var reactions: []
    property bool answerable: true
    property var who: ({})
    property Item hoveredPill: null
    signal picked(string emoji)
    signal whoWanted()

    function tipOf(pill: var): string {
        const named = who[pill.modelData.emoji] ?? ""
        const act = pill.mine ? "Take yours back" : `React ${pill.modelData.emoji}`
        return named !== "" ? `${named}\n${act}` : act
    }
    onWhoChanged: if (hoveredPill) Tip.hover(hoveredPill, tipOf(hoveredPill))

    readonly property real padX: 7
    readonly property real padY: 1
    readonly property real above: 4
    readonly property real below: 1
    readonly property real wordsAlpha: 0.85
    readonly property real mineAlpha: 0.22
    readonly property real mineEdgeAlpha: 0.55
    readonly property int customEmoji: 16
    readonly property int countGap: 3

    spacing: Tokens.chatMarkGap
    topPadding: above
    bottomPadding: below

    Repeater {
        model: pills.reactions
        delegate: Rectangle {
            id: pill
            required property var modelData
            readonly property bool mine: !!modelData.mine
            implicitWidth: label.implicitWidth + 2 * pills.padX
            implicitHeight: label.implicitHeight + 2 * pills.padY
            radius: height / 2
            color: mine ? Theme.alpha(Theme.accent, pills.mineAlpha)
                        : Theme.alpha(Theme.fg, Tokens.fill + (hover.hovered && pills.answerable ? Tokens.hover : 0))
            border.width: 1
            border.color: mine ? Theme.alpha(Theme.accent, pills.mineEdgeAlpha) : "transparent"
            Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
            Row {
                id: label
                anchors.centerIn: parent
                spacing: pills.countGap
                Image {
                    id: customEmoji
                    visible: status === Image.Ready
                    anchors.verticalCenter: parent.verticalCenter
                    width: pills.customEmoji
                    height: pills.customEmoji
                    source: (pill.modelData.picture ?? "") !== "" ? "file://" + pill.modelData.picture : ""
                    sourceSize: Qt.size(Math.ceil(width * Shell.devicePixelRatio(customEmoji)), Math.ceil(height * Shell.devicePixelRatio(customEmoji)))
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                }
                Txt {
                    visible: text !== ""
                    num: true
                    anchors.verticalCenter: parent.verticalCenter
                    text: customEmoji.visible ? (pill.modelData.count > 1 ? String(pill.modelData.count) : "")
                        : pill.modelData.count > 1 ? `${pill.modelData.emoji} ${pill.modelData.count}` : pill.modelData.emoji
                    size: Tokens.secondary
                    color: pill.mine ? Theme.fg : Theme.alpha(Theme.fg, pills.wordsAlpha)
                }
            }
            HoverHandler {
                id: hover
                enabled: pills.answerable
                cursorShape: Qt.PointingHandCursor
                onHoveredChanged: {
                    pills.hoveredPill = hovered ? pill : null
                    if (!hovered) {
                        Tip.leave(pill)
                        return
                    }
                    Tip.hover(pill, pills.tipOf(pill))
                    pills.whoWanted()
                }
            }
            TapHandler {
                enabled: pills.answerable
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: pills.picked(pill.mine ? "" : pill.modelData.emoji)
            }
        }
    }
}
