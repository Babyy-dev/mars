pragma ComponentBehavior: Bound
import QtQuick

Menu {
    id: meMenu

    property string service
    property var snapshot: ({})
    property int workspaces: 0
    property bool everywhere: false
    property string draftEmoji
    property string draftEmojiFile
    property string draftText
    property string draftClear

    readonly property var me: meTopic.ready ? meTopic.data : snapshot
    readonly property string keptLine: (me.until ?? 0) > 0 ? me.until_line ?? "" : ""
    readonly property string firstClear: keptLine !== "" ? "kept" : "Never"
    readonly property bool hasStatus: (me.text ?? "") !== "" || (me.emoji ?? "") !== ""
    readonly property bool changed: draftEmoji !== (me.emoji ?? "") || draftText.trim() !== (me.text ?? "") || draftClear !== firstClear
    readonly property bool savable: changed && (draftText.trim() !== "" || draftEmoji !== "")
    readonly property bool paused: (me.paused_line ?? "") !== ""
    readonly property var clearChoices: (keptLine !== "" ? [{ key: "kept", name: keptLine }] : [])
        .concat((me.clear_after ?? []).map(pill => ({ key: pill.name, name: pill.name, seconds: pill.seconds, ends: pill.ends ?? "" })))
    readonly property var pauseChoices: [30, 60, 120].map(minutes => ({ name: Format.duration(minutes * 60), minutes: minutes })).concat([
        { name: "Until tomorrow" }])
    readonly property var statusRows: (me.choices ?? []).map(choice => [[choice.emoji, choice.text, choice.clear, choice.emoji_file ?? ""],
        () => meMenu.setStatus(choice.emoji, choice.text, { seconds: choice.seconds, ends: choice.ends ?? "" }), "emoji"])
    readonly property var everywhereRow: ["Set for all workspaces", () => meMenu.everywhere = !meMenu.everywhere,
        everywhere ? "checked" : "unchecked"]
    readonly property var rows: workspaces < 2 ? statusRows : statusRows.length ? [everywhereRow, null].concat(statusRows) : [everywhereRow]

    function offer(row: Item, rowMe: var): void {
        service = rowMe.service ?? ""
        snapshot = rowMe
        everywhere = false
        draftEmoji = rowMe.emoji ?? ""
        draftEmojiFile = rowMe.emoji_file ?? ""
        draftText = rowMe.text ?? ""
        draftClear = firstClear
        held = row
        overChoices = editor
        underChoices = availability
        over(row, rows, "")
    }
    onStatusRowsChanged: if (open && !leaving) choices = rows

    function act(verb: string, more: var): void {
        Core.call(verb, Object.assign({ service: service, all: everywhere }, more), Core.logged(`inbox: ${verb}`))
    }
    function setStatus(emoji: string, text: string, clear: var): void {
        act("inbox.set_status", Object.assign({ emoji: emoji, text: text }, clear))
    }
    function secondsUntil(end: date): int {
        return Math.max(1, Math.ceil((end.getTime() - Date.now()) / 1000))
    }
    function nextMorning(): date {
        const morning = new Date()
        if (morning.getHours() >= Tokens.pauseNightEndHour)
            morning.setDate(morning.getDate() + 1)
        morning.setHours(Tokens.pauseMorningHour, 0, 0, 0)
        return morning
    }
    function clearOf(key: string): var {
        if (key === "kept")
            return { seconds: secondsUntil(new Date((me.until ?? 0) * 1000)), ends: "" }
        const pill = clearChoices.find(choice => choice.key === key)
        return { seconds: pill?.seconds ?? 0, ends: pill?.ends ?? "" }
    }
    function save(): void {
        if (!savable)
            return
        setStatus(draftEmoji, draftText.trim(), clearOf(draftClear))
        leave()
    }
    function clearStatus(): void {
        setStatus("", "", { seconds: 0, ends: "" })
        leave()
    }
    function pause(choice: var): void {
        act("inbox.pause", { minutes: choice.minutes ?? Math.max(1, Math.ceil(secondsUntil(nextMorning()) / 60)) })
    }

    Topic {
        id: meTopic
        name: meMenu.open && meMenu.service !== "" && meMenu.Window.window !== null && meMenu.Window.window.visible ? `inbox.me/${meMenu.service}` : ""
    }

    Component {
        id: editor
        Column {
            width: Tokens.mePopoverWidth
            spacing: Tokens.controlGap
            Component.onCompleted: Qt.callLater(statusField.focusField)

            Row {
                x: meMenu.rowInset
                width: parent.width - 2 * meMenu.rowInset
                spacing: Tokens.controlGap
                EmojiButton {
                    id: emojiButton
                    emoji: meMenu.draftEmoji
                    picture: meMenu.draftEmojiFile
                    tip: "Choose an emoji"
                    onClicked: EmojiAsk.ask(emoji => {
                        meMenu.draftEmoji = emoji
                        meMenu.draftEmojiFile = ""
                    })
                }
                Field {
                    id: statusField
                    width: parent.width - emojiButton.width - parent.spacing
                    placeholder: "What's your status?"
                    maxLength: Tokens.statusTextMost
                    Component.onCompleted: setText(meMenu.draftText)
                    onTextChanged: meMenu.draftText = text
                    onAccepted: meMenu.save()
                }
            }
            Txt {
                leftPadding: meMenu.rowInset
                role: "header"
                text: "Clear after"
            }
            PillRow {
                x: meMenu.rowInset
                width: parent.width - 2 * meMenu.rowInset
                choices: meMenu.clearChoices
                chosen: meMenu.draftClear
                onPicked: key => meMenu.draftClear = key
            }
            Item {
                width: parent.width
                height: Tokens.buttonHeight
                Row {
                    anchors.right: parent.right
                    anchors.rightMargin: meMenu.rowInset
                    spacing: Tokens.controlGap
                    Button {
                        visible: meMenu.hasStatus
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Clear status"
                        onClicked: meMenu.clearStatus()
                    }
                    Button {
                        anchors.verticalCenter: parent.verticalCenter
                        kind: "primary"
                        text: "Save"
                        enabled: meMenu.savable
                        onClicked: meMenu.save()
                    }
                }
            }
        }
    }

    Component {
        id: availability
        Column {
            width: Tokens.mePopoverWidth
            spacing: Tokens.controlGap
            LabelledPills {
                width: parent.width
                height: meMenu.rowHeight
                inset: meMenu.rowInset
                label: "Show me as"
                choices: [{ key: "active", name: "Active" }, { key: "away", name: "Away" }]
                chosen: meMenu.me.away_by_hand ? "away" : "active"
                onPicked: key => meMenu.act("inbox.set_presence", { away: key === "away" })
            }
            Txt {
                leftPadding: meMenu.rowInset
                role: "header"
                text: "Pause notifications"
            }
            Item {
                width: parent.width
                height: Tokens.buttonHeight
                Fade {
                    current: !meMenu.paused
                    anchors.fill: parent
                    Row {
                        x: meMenu.rowInset
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: Tokens.controlGap
                        Repeater {
                            model: meMenu.pauseChoices
                            PillButton {
                                required property var modelData
                                text: modelData.name
                                onClicked: meMenu.pause(modelData)
                            }
                        }
                    }
                }
                Fade {
                    current: meMenu.paused
                    anchors.fill: parent
                    ActionLine {
                        width: parent.width
                        height: parent.height
                        inset: meMenu.rowInset
                        glyph: Tokens.glyphPaused
                        text: meMenu.me.paused_line ?? ""
                        action: "Resume"
                        onActed: meMenu.act("inbox.pause", { minutes: 0 })
                    }
                }
            }
        }
    }
}
