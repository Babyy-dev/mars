pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: card

    required property var pairing
    required property var setup
    property bool askedForSetup: false
    property real now: Date.now() / 1000
    readonly property var asking: pairing.asking ?? null
    readonly property string ended: pairing.ended ?? ""
    readonly property bool settingUp: setup !== null && setup.state !== "off"
    readonly property bool appArrived: settingUp && (setup.downloads ?? 0) > 0
    readonly property bool gettingApp: (settingUp || askedForSetup) && !appArrived && asking === null && ended === ""
    readonly property bool phoneJoined: gettingApp && (setup?.phones ?? 0) > 0
    readonly property string face: asking !== null ? "device" : gettingApp ? "wifi" : "code"
    readonly property string mode: ended !== "" ? ended
                                 : asking !== null ? (asking.answered ? "pairing" : "confirm")
                                 : gettingApp ? (phoneJoined ? "joined" : "join")
                                 : "code"
    readonly property int secondsLeft: Math.max(0, Math.round((pairing.closes_at ?? 0) - now))
    readonly property string countdown: Format.clock(secondsLeft)
    readonly property string name: asking?.name ?? ""
    readonly property string about: asking && asking.model ? `${asking.model}. ` : ""
    readonly property int downloaded: setup && setup.total > 0 ? Math.round(100 * setup.sent / setup.total) : 0
    readonly property int setupMinutes: setup && setup.closes_at > 0 ? Math.max(1, Math.ceil((setup.closes_at - now) / 60)) : 0

    signal answered(bool accept)
    signal cancelled()
    signal newCode()
    signal setupWanted()
    signal setupNotWanted()

    width: parent ? parent.width : implicitWidth
    implicitHeight: body.height + Tokens.askBelow

    Timer {
        interval: Tokens.countdownTickMs
        repeat: true
        triggeredOnStart: true
        running: card.visible && (card.pairing.closes_at ?? 0) > 0 && card.ended === ""
        onTriggered: card.now = Date.now() / 1000
    }

    Item {
        id: body
        x: Tokens.pad
        width: card.width - 2 * Tokens.pad
        height: Math.max(stage.height, copy.height + Tokens.askSide + buttons.height)

        Item {
            id: stage
            width: Tokens.pairStage
            height: Tokens.pairStage

            BlurFade {
                anchors.fill: parent
                current: card.face === "code"
                QrTile {
                    anchors.centerIn: parent
                    paper: true
                    box: Tokens.pairStage
                    rows: card.pairing.rows ?? []
                    over: card.ended === "expired" ? "Expired" : ""
                    overGlyph: Tokens.glyphClose
                }
            }
            BlurFade {
                anchors.fill: parent
                current: card.face === "wifi"
                QrTile {
                    anchors.centerIn: parent
                    paper: true
                    box: Tokens.pairStage
                    rows: card.setup?.rows ?? []
                    over: card.phoneJoined ? "A phone joined" : ""
                    overGlyph: Tokens.glyphCheck
                }
            }
            BlurFade {
                anchors.fill: parent
                current: card.face === "device"
                DevicePortrait {
                    anchors.fill: parent
                    screen: card.asking?.screen ?? null
                    mark: card.mode === "pairing" ? "busy" : card.mode === "paired" ? "done"
                        : card.mode === "declined" || card.mode === "failed" ? card.mode : ""
                }
            }
        }

        Column {
            id: copy
            x: stage.width + Tokens.askStepsIndent
            width: body.width - x
            spacing: Tokens.pairCopyGap

            Txt {
                width: parent.width
                visible: text !== ""
                role: "accent"
                text: card.gettingApp ? "Step 1 of 2 · Get the app"
                    : card.appArrived && card.mode === "code" ? "Step 2 of 2 · Pair" : ""
            }
            Txt {
                objectName: "link.pairing.title"
                width: parent.width
                role: "title"
                wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                maximumLineCount: 3
                elide: Text.ElideRight
                text: ({
                    code: card.appArrived ? "mars-link is on the phone. Scan this with it."
                                          : "Scan this code with the phone or tablet",
                    join: "Point the phone's camera at this code to join the setup network",
                    joined: "A phone joined. Install mars-link from the page that opened on it.",
                    confirm: `“${card.name}” wants to pair`,
                    pairing: `“${card.name}” wants to pair`,
                    paired: `Paired with ${card.name}`,
                    declined: "Not paired",
                    expired: "This code ran out",
                    failed: `Couldn't pair with ${card.name}`
                })[card.mode] ?? ""
            }
            InsetCard {
                visible: card.mode === "join" && (card.setup?.ssid ?? "") !== ""
                Column {
                    Txt { role: "strong"; text: card.setup?.ssid ?? "" }
                    Txt { role: "sub"; mono: true; text: card.setup?.password ?? "" }
                }
            }
            Txt {
                width: parent.width
                visible: text !== ""
                role: "sub"
                wrapMode: Text.Wrap
                text: ({
                    code: (card.appArrived ? "Open mars-link and tap Pair with a laptop." : "In mars-link, tap Pair with a laptop.")
                          + ((card.pairing.closes_at ?? 0) > 0 ? ` The code works for ${card.countdown} more.` : ""),
                    join: card.setup?.state === "starting" ? (card.setup.detail || "Opening the setup network…")
                        : "A page opens on the phone with mars-link to install."
                          + (card.setupMinutes > 0 ? ` The network closes after pairing, or in ${Format.duration(card.setupMinutes * 60)}.` : ""),
                    joined: `Downloading mars-link · ${card.downloaded}%`,
                    confirm: `${card.about}Pair only a device you have in hand.`,
                    pairing: `${card.about}Pair only a device you have in hand.`,
                    paired: "It's in the list now.",
                    declined: `${card.name} was told no. It can scan a new code to try again.`,
                    expired: "Codes last 5 minutes, so an old photo of one can't be used later.",
                    failed: "It stopped answering. Keep it on the same Wi-Fi as this laptop or plug it in, then scan a new code."
                })[card.mode] ?? ""
            }
            LevelBar {
                width: parent.width
                visible: card.mode === "joined"
                color: Theme.accent
                value: card.downloaded / 100
            }
            Txt {
                width: parent.width
                visible: card.mode === "joined"
                role: "sub"
                wrapMode: Text.Wrap
                text: "The pairing code shows here once the download finishes."
            }
        }

        Item {
            id: buttons
            x: copy.x
            y: body.height - height
            width: copy.width
            height: Math.max(leftButtons.height, rightButtons.height)

            Button {
                id: leftButtons
                objectName: "link.pairing.setup"
                anchors.verticalCenter: parent.verticalCenter
                visible: (card.mode === "code" && !card.appArrived) || card.mode === "join"
                kind: "link"
                text: card.mode === "join" ? "The phone has mars-link" : "The phone doesn't have mars-link yet"
                onClicked: card.mode === "join" ? card.setupNotWanted() : card.setupWanted()
            }
            Row {
                id: rightButtons
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                spacing: Tokens.controlGap

                StateLine {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: card.mode === "pairing" || card.mode === "paired"
                    dot: card.mode === "paired" ? "on" : ""
                    word: card.mode === "paired" ? "Paired" : "Pairing…"
                }
                Button {
                    objectName: "link.pairing.cancel"
                    anchors.verticalCenter: parent.verticalCenter
                    visible: card.mode !== "pairing" && card.mode !== "paired"
                    kind: "plain"
                    filled: true
                    text: card.mode === "confirm" ? "Decline" : card.mode === "declined" ? "Done" : "Cancel"
                    onClicked: card.mode === "confirm" ? card.answered(false) : card.cancelled()
                }
                Button {
                    objectName: "link.pairing.pair"
                    anchors.verticalCenter: parent.verticalCenter
                    visible: card.mode === "confirm"
                    kind: "primary"
                    text: "Pair"
                    onClicked: card.answered(true)
                }
                Button {
                    objectName: "link.pairing.again"
                    anchors.verticalCenter: parent.verticalCenter
                    visible: card.mode === "declined" || card.mode === "expired" || card.mode === "failed"
                    kind: "primary"
                    text: "New Code"
                    onClicked: card.newCode()
                }
            }
        }
    }
}
