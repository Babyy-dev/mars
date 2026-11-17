pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: row

    property string title
    property string lead
    property string leadClass
    property string leadTint
    property url icon
    property var iconNames: null
    property string sub
    property string value
    property bool valueNum: false
    property bool check: false
    property bool chevron: false
    property string size: ""
    property bool clickable: false
    property bool pending: false
    property bool busy: false
    property bool held: false
    property bool indent: false
    property Component extra: null
    property Component trail: null
    property Component subLead: null
    property Component below: null
    property bool titleStrong: false
    property color titleColor: Theme.fg
    property color mark: "transparent"
    property string markShape: "bar"
    property bool subNum: false
    property bool subError: false
    property string subTone: ""
    property int titleLines: 1
    property string tip
    property bool faded: false
    property bool editing: false
    readonly property Item editSlot: slot
    signal clicked()

    readonly property int heightTall: 48
    readonly property int heightShort: 32
    readonly property int heightNormal: 36
    readonly property int wrappedTitleRoom: 12
    readonly property int belowGap: 12
    readonly property int belowDrop: 2
    readonly property int leadWidth: 28
    readonly property real evenRowNudge: 0.5
    readonly property real fadedOpacity: 0.5
    readonly property real leadGlyphAlpha: 0.75
    readonly property int flagSize: 18
    readonly property int tickSize: 14
    readonly property int valueMaxChars: 22
    readonly property real averageCharWidth: 0.6
    readonly property bool first: Positioner.isFirstItem
    readonly property Item belowItem: belowLoader.item as Item
    readonly property var groupHost: parent ? parent.parent : null
    readonly property bool hasMark: mark.a > 0
    readonly property bool emojiLead: leadClass === "flag" && lead.codePointAt(0) >= 0x1F1E6 && lead.codePointAt(0) <= 0x1F1FF
    readonly property int sep: first ? 0 : 1
    readonly property real bodyHeight: Math.max(size === "tall" ? heightTall : size === "short" ? heightShort : heightNormal, texts.implicitHeight + (titleLines > 1 ? wrappedTitleRoom : 0))
    width: parent ? parent.width : implicitWidth
    implicitHeight: bodyHeight + sep + (belowItem ? belowItem.implicitHeight + belowGap : 0)
    opacity: faded ? fadedOpacity : 1
    implicitWidth: 200

    Rectangle {
        visible: !row.first
        x: row.indent ? Tokens.textIndent : Tokens.pad
        width: row.width - x - Tokens.pad
        height: 1
        color: Theme.alpha(Theme.fg, Tokens.divider)
    }

    Rectangle {
        y: row.sep
        width: row.width
        height: row.bodyHeight
        readonly property real corner: row.groupHost && row.groupHost.radius !== undefined ? row.groupHost.radius : 0
        topLeftRadius: row.first ? corner : 0
        topRightRadius: row.first ? corner : 0
        bottomLeftRadius: row.Positioner.isLastItem ? corner : 0
        bottomRightRadius: row.Positioner.isLastItem ? corner : 0
        color: row.pending ? Theme.alpha(Theme.fg, Tokens.selected)
             : row.clickable && (mouse.containsMouse || row.held) ? Theme.alpha(Theme.fg, Tokens.hover)
             : Theme.alpha(Theme.fg, 0)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }

    Item {
        id: leadBox
        x: Tokens.pad
        y: row.sep
        width: visible ? row.leadWidth : 0
        height: row.bodyHeight
        visible: row.lead !== "" || row.icon.toString() !== "" || row.hasMark || !!row.iconNames
        Badge {
            anchors.centerIn: parent
            visible: row.leadClass.indexOf("badge") >= 0
            glyph: row.lead
            on: row.leadClass.indexOf(" on") >= 0
            alert: row.leadClass.indexOf("alert") >= 0
            attention: row.leadClass.indexOf("attention") >= 0
            tint: row.leadTint
        }
        Glyph {
            anchors.centerIn: parent
            anchors.verticalCenterOffset: row.evenRowNudge
            visible: row.lead !== "" && row.leadClass.indexOf("badge") < 0 && !row.emojiLead && !leadIcon.visible
            text: row.lead
            color: row.leadClass === "flag" ? Theme.fg : Theme.alpha(Theme.fg, row.leadGlyphAlpha)
            font.pixelSize: row.leadClass === "flag" ? row.flagSize : Tokens.glyph
        }
        Txt {
            anchors.centerIn: parent
            anchors.horizontalCenterOffset: row.evenRowNudge
            visible: row.emojiLead
            text: row.lead
            font.family: Tokens.fontEmoji
            size: row.flagSize * Tokens.emojiScale
        }
        Icon {
            id: leadIcon
            anchors.centerIn: parent
            visible: !!row.iconNames && row.icon.toString() === "" && !missing
            names: row.iconNames
            symbolic: false
            size: Tokens.leadIcon
        }
        Rectangle {
            visible: row.hasMark
            readonly property bool dot: row.markShape === "dot"
            readonly property int dotSize: 10
            readonly property int barWidth: 4
            readonly property int barHeight: 28
            x: dot ? 9 : 12
            anchors.verticalCenter: parent.verticalCenter
            width: dot ? dotSize : barWidth
            height: dot ? dotSize : barHeight
            radius: width / 2
            color: row.mark
        }
        Image {
            anchors.centerIn: parent
            visible: row.icon.toString() !== ""
            source: row.icon
            sourceSize: Qt.size(Tokens.leadIcon, Tokens.leadIcon)
        }
    }

    Column {
        id: texts
        x: leadBox.visible ? 2 * Tokens.pad + row.leadWidth : Tokens.pad
        width: row.editing ? Math.min(Math.ceil(titleMetrics.advanceWidth), (tail.x - x) / 2) : tail.x - x
        TextMetrics { id: titleMetrics; font: titleText.font; text: row.title }
        y: row.sep + (row.bodyHeight - height) / 2 + row.evenRowNudge
        Txt {
            id: titleText
            width: parent.width
            text: row.title
            elide: Text.ElideRight
            wrapMode: row.titleLines > 1 ? Text.Wrap : Text.NoWrap
            maximumLineCount: row.titleLines
            color: row.titleColor
            role: row.titleStrong ? "strong" : ""
        }
        Row {
            width: parent.width
            visible: row.sub !== ""
            Loader {
                sourceComponent: row.subLead
                active: row.subLead !== null
                anchors.verticalCenter: parent.verticalCenter
            }
            Txt {
                width: parent.width - x
                text: row.sub
                elide: Text.ElideRight
                num: row.subNum
                size: Tokens.secondary
                color: row.subError ? Theme.red : row.subTone === "attention" ? Theme.orange : row.subTone === "accent" ? Theme.accent : Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            }
        }
    }

    Item {
        id: slot
        visible: row.editing
        x: texts.x + texts.width + Tokens.markGap
        y: row.sep
        width: tail.x - x
        height: row.bodyHeight
    }

    Row {
        id: tail
        x: row.width - Tokens.pad - width
        y: row.sep
        height: row.bodyHeight
        Txt {
            visible: row.value !== "" && !row.editing
            height: parent.height
            leftPadding: Tokens.markGap
            text: row.value
            num: row.valueNum
            elide: Text.ElideRight
            width: Math.min(implicitWidth, row.valueMaxChars * font.pixelSize * row.averageCharWidth + leftPadding)
            color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            topPadding: 1
        }
        Glyph {
            visible: row.check
            height: parent.height
            width: Tokens.glyph + Tokens.markGap
            leftPadding: Tokens.markGap
            text: "\u{F012C}"
            color: Theme.accent
            font.pixelSize: row.tickSize
        }
        Item {
            visible: row.busy
            width: Tokens.markGap + busySpinner.width
            height: parent.height
            Spinner { id: busySpinner; x: Tokens.markGap; anchors.verticalCenter: parent.verticalCenter; spinning: row.busy }
        }
        Loader {
            sourceComponent: row.extra
            active: row.extra !== null
            anchors.verticalCenter: parent.verticalCenter
        }
        Loader {
            sourceComponent: row.trail
            active: row.trail !== null
            anchors.verticalCenter: parent.verticalCenter
            x: Tokens.pad
        }
        Glyph {
            visible: row.chevron
            height: parent.height
            width: Tokens.chevronWidth + Tokens.chevronGap
            leftPadding: Tokens.chevronGap
            text: Tokens.glyphNext
            color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
            font.pixelSize: Tokens.secondary
        }
    }

    Loader {
        id: belowLoader
        x: texts.x
        y: row.sep + row.bodyHeight + row.belowDrop
        width: row.width - x - Tokens.pad
        sourceComponent: row.below
        active: row.below !== null
        z: 1
    }

    HoverHandler {
        enabled: row.tip !== ""
        onHoveredChanged: hovered ? Tip.hover(row, row.tip) : Tip.leave(row)
    }
    onTipChanged: if (tip === "") Tip.leave(row)

    MouseArea {
        id: mouse
        anchors.fill: parent
        enabled: row.clickable
        hoverEnabled: true
        onPressed: Tip.leave(row)
        onClicked: row.clicked()
        z: -1
    }
}
        cursorShape: Qt.PointingHandCursor
