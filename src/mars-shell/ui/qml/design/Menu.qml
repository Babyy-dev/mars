pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: menu

    property var choices: []
    property string heading: ""
    property point at: Qt.point(0, 0)
    property bool open: false
    property bool leaving: false
    property Item held: null
    property Item returnTo: null
    property Component overChoices: null
    property Component underChoices: null
    property bool upward: false
    signal closed()

    readonly property real from: Tokens.reducedMotion ? 1 : 0.90
    readonly property real to: Tokens.reducedMotion ? 1 : 0.96
    readonly property real drop: Tokens.reducedMotion ? 0 : 4
    readonly property real minWidth: 170
    readonly property real screenMargin: 4
    readonly property real rowHeight: 30
    readonly property real lineHeight: 9
    readonly property real rowInset: 10
    readonly property real headingPadY: 4
    readonly property real glyphColumn: 26
    readonly property int pictureSize: 16
    readonly property real detailGap: 12

    visible: open
    z: 1000
    anchors.fill: parent

    function under(item: Item, list: var, head: string): void {
        popup(item, item.width / 2, item.height, list, head)
    }
    function over(item: Item, list: var, head: string): void {
        upward = true
        popup(item, item.width / 2, 0, list, head)
    }
    function popup(item: Item, x: real, y: real, list: var, head: string): void {
        const root = item.Window.window ? item.Window.window.contentItem : null
        if (!root || ((!list || !list.length) && !overChoices && !underChoices))
            return
        const had = item.Window.window.activeFocusItem
        if (!open && had && !_inside(had))
            returnTo = had
        parent = root
        const p = item.mapToItem(root, x, y)
        choices = list
        heading = head ?? ""
        column.toTop()
        at = p
        limit.stop()
        leaving = false
        open = true
        if (held) held.held = true
        card.forceActiveFocus()
        scaling.jump(from)
        alpha.jump(0)
        scaling.feel = Feels.unfold
        scaling.target = 1
        alpha.target = 1
    }

    function dismiss(): void {
        limit.stop()
        upward = false
        overChoices = null
        underChoices = null
        const hadKeys = card.activeFocus || catcher.activeFocus
        open = false
        leaving = false
        if (held) held.held = false
        if (hadKeys && returnTo)
            returnTo.forceActiveFocus()
        closed()
    }

    function _checkable(choice: var): bool {
        return choice !== null && (choice.indexOf("checked") >= 2 || choice.indexOf("unchecked") >= 2)
    }
    function _flipped(choice: var): var {
        return choice.slice(0, 2).concat(choice.slice(2).map(style => style === "checked" ? "unchecked" : style === "unchecked" ? "checked" : style))
    }

    function _inside(item: Item): bool {
        for (let p = item; p; p = p.parent)
            if (p === menu)
                return true
        return false
    }

    function leave(): void {
        if (leaving)
            return
        leaving = true
        scaling.feel = Feels.leave
        scaling.target = to
        alpha.target = 0
        limit.restart()
    }

    function choose(choice: var): void {
        if (leaving || choice.indexOf("disabled") >= 2)
            return
        const call = choice[1]
        if (_checkable(choice)) {
            choices = choices.map(entry => entry === choice ? _flipped(entry) : entry)
            call()
            return
        }
        if (typeof call === "object" && call !== null) {
            overChoices = null
            underChoices = null
            const inner = typeof call[1] === "function" ? call[1]() : call[1]
            popup(menu.parent, at.x, at.y, inner && inner.length ? inner : [["Nothing here", null, "disabled"]], call[0])
            return
        }
        leave()
        if (typeof call === "function")
            call()
        const w = menu.Window.window
        const now = w ? w.activeFocusItem : null
        if (now && !_inside(now))
            returnTo = now
        if (open)
            catcher.forceActiveFocus()
    }

    component BetweenLine: Item {
        x: Tokens.menuPad
        width: column.width - 2 * Tokens.menuPad
        height: menu.lineHeight
        Rectangle {
            y: (menu.lineHeight - 1) / 2
            width: parent.width
            height: 1
            color: Theme.alpha(Theme.fg, Tokens.divider)
        }
    }

    Spring { id: scaling; feel: Feels.unfold; target: 1 }
    Spring {
        id: alpha
        feel: Feels.fade
        target: 1
        onValueChanged: if (menu.leaving && value < 0.02) menu.dismiss()
        onSettled: if (menu.leaving) menu.dismiss()
    }
    Timer { id: limit; interval: Feels.leaveLimitMs; onTriggered: menu.dismiss() }

    Item {
        id: catcher
        Keys.onPressed: event => {
            if (!menu.leaving)
                return
            const target = menu.returnTo
            menu.dismiss()
            const k = event.key
            if (target && k !== Qt.Key_Return && k !== Qt.Key_Enter && k !== Qt.Key_Escape && k !== Qt.Key_Space)
                Shell.forwardKey(target, event)
            event.accepted = true
        }
    }

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
        hoverEnabled: true
        onPressed: Qt.callLater(menu.dismiss)
    }

    FocusScope {
        id: card
        readonly property real w: Math.max(menu.minWidth, column.implicitWidth) + 2 * Tokens.menuPad
        readonly property real h: column.implicitHeight + 2 * Tokens.menuPad
        readonly property real margin: menu.screenMargin
        readonly property real whole: column.contentHeight + 2 * Tokens.menuPad
        readonly property real roomBelow: menu.height - menu.at.y - 2 * margin
        readonly property real roomAbove: menu.at.y - 2 * margin
        readonly property bool down: menu.upward ? roomAbove < whole && roomBelow > roomAbove
                                                 : roomBelow >= whole || roomBelow >= roomAbove
        x: Math.max(margin, Math.min(menu.at.x - w / 2, menu.width - w - margin))
        y: down ? menu.at.y + margin : menu.at.y - margin - h
        width: w
        height: h
        opacity: Math.max(0, Math.min(1, alpha.value))
        enabled: !menu.leaving
        transform: [
            Scale {
                origin.x: menu.at.x - card.x
                origin.y: menu.at.y - card.y
                xScale: scaling.value
                yScale: scaling.value
            },
            Translate { y: (card.down ? -1 : 1) * menu.drop * (1 - Math.max(0, Math.min(1, alpha.value))) }
        ]
        Keys.onEscapePressed: menu.dismiss()
        Keys.onUpPressed: column.move(-1)
        Keys.onDownPressed: column.move(1)
        Keys.onReturnPressed: if (column.focusIndex >= 0) menu.choose(menu.choices[column.focusIndex])

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.AllButtons
            hoverEnabled: true
        }
        Shadow {
            card: bg
            radius: Tokens.inner
            layers: Tokens.shadowMenu
            room: Tokens.shadowMenuRoom
        }
        GlassFace {
            id: bg
            anchors.fill: parent
            radius: Tokens.inner
            ground: 1
            edgeAlpha: Tokens.divider
        }
        ScrollBox {
            id: column
            x: Tokens.menuPad
            y: Tokens.menuPad
            width: card.width - 2 * Tokens.menuPad
            maxHeight: Math.max(menu.rowHeight, (card.down ? card.roomBelow : card.roomAbove) - 2 * Tokens.menuPad)
            property int focusIndex: -1
            function move(d: int): void {
                let i = focusIndex
                for (let n = 0; n < menu.choices.length; ++n) {
                    i = (i + d + menu.choices.length) % menu.choices.length
                    if (menu.choices[i] !== null) {
                        focusIndex = i
                        const shown = entries.itemAt(i)
                        intoView(shown.y, shown.y + shown.height, false)
                        return
                    }
                }
            }
            Loader {
                active: menu.overChoices !== null
                visible: active
                sourceComponent: menu.overChoices
            }
            BetweenLine { visible: menu.overChoices !== null && menu.choices.length > 0 }
            Txt {
                visible: menu.heading !== ""
                leftPadding: menu.rowInset
                topPadding: menu.headingPadY
                bottomPadding: menu.headingPadY
                text: menu.heading
                size: Tokens.secondary
                font.weight: Font.DemiBold
                color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            }
            Repeater {
                id: entries
                model: menu.choices.length
                delegate: Item {
                    id: entry
                    required property int index
                    readonly property var modelData: menu.choices[index]
                    readonly property bool line: modelData === null
                    readonly property var name: line ? null : modelData[0]
                    readonly property bool parts: typeof name === "object" && name !== null
                    readonly property var styles: line ? [] : modelData.slice(2)
                    readonly property bool ticks: menu.choices.some(c => c !== null && c.slice(2).indexOf("current") >= 0)
                    readonly property bool checkable: menu._checkable(modelData)
                    width: column.width
                    height: line ? menu.lineHeight : menu.rowHeight
                    Rectangle {
                        visible: entry.line
                        x: Tokens.menuPad
                        y: (menu.lineHeight - 1) / 2
                        width: parent.width - 2 * Tokens.menuPad
                        height: 1
                        color: Theme.alpha(Theme.fg, Tokens.divider)
                    }
                    Rectangle {
                        visible: !entry.line && column.focusIndex !== entry.index
                        anchors.fill: parent
                        radius: Tokens.inner - Tokens.menuPad
                        color: Theme.alpha(Theme.fg, hover.hovered ? Tokens.selected : 0)
                        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
                    }
                    Rectangle {
                        visible: !entry.line && column.focusIndex === entry.index
                        anchors.fill: parent
                        radius: Tokens.inner - Tokens.menuPad
                        color: Theme.alpha(Theme.fg, Tokens.selected)
                    }
                    Item {
                        visible: !entry.line
                        anchors.fill: parent
                        Row {
                            x: menu.rowInset
                            height: parent.height
                            width: parent.width - 2 * menu.rowInset
                            Item {
                                id: choiceLead
                                readonly property string picture: entry.parts ? entry.name[3] ?? "" : ""
                                readonly property bool emoji: entry.styles.indexOf("emoji") >= 0
                                visible: entry.parts && (entry.name[0] !== "" || picture !== "")
                                height: parent.height
                                width: menu.glyphColumn
                                Glyph {
                                    visible: entry.parts && entry.name[0] !== "" && !choiceLead.emoji && pictured.status !== Image.Ready
                                    height: parent.height
                                    width: parent.width
                                    horizontalAlignment: Text.AlignLeft
                                    text: entry.parts ? entry.name[0] : ""
                                    font.pixelSize: Tokens.body
                                    color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
                                }
                                AccountPicture {
                                    id: pictured
                                    anchors.verticalCenter: parent.verticalCenter
                                    size: menu.pictureSize
                                    picture: choiceLead.emoji ? "" : choiceLead.picture
                                }
                                StatusEmoji {
                                    anchors.verticalCenter: parent.verticalCenter
                                    emoji: choiceLead.emoji && entry.parts ? entry.name[0] : ""
                                    picture: choiceLead.emoji ? choiceLead.picture : ""
                                }
                            }
                            Txt {
                                height: parent.height
                                text: entry.parts ? entry.name[1] : (entry.name ?? "")
                                color: entry.styles.indexOf("danger") >= 0 ? Theme.red
                                     : entry.styles.indexOf("disabled") >= 0 ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha) : Theme.fg
                            }
                            Txt {
                                visible: entry.parts && (entry.name[2] ?? "") !== ""
                                height: parent.height
                                leftPadding: menu.detailGap
                                num: true
                                text: entry.parts ? (entry.name[2] ?? "") : ""
                                size: Tokens.secondary
                                color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
                            }
                        }
                        RoundCheck {
                            visible: entry.checkable
                            anchors.right: parent.right
                            anchors.rightMargin: menu.rowInset
                            anchors.verticalCenter: parent.verticalCenter
                            chosen: entry.styles.indexOf("checked") >= 0
                        }
                        Glyph {
                            visible: entry.ticks
                            anchors.right: parent.right
                            anchors.rightMargin: menu.rowInset
                            height: parent.height
                            text: entry.styles.indexOf("current") >= 0 ? "\u{F012C}" : ""
                            color: Theme.accent
                            font.pixelSize: Tokens.title
                        }
                        HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: menu.choose(entry.modelData) }
                    }
                }
            }
            BetweenLine { visible: menu.underChoices !== null && (menu.choices.length > 0 || menu.overChoices !== null) }
            Loader {
                active: menu.underChoices !== null
                visible: active
                sourceComponent: menu.underChoices
            }
        }
    }
}
