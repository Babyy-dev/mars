pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: face

    required property string connector
    property string output
    property bool locked: false
    readonly property alias logoIcon: logo
    readonly property alias claudeIcon: claudeReveal
    readonly property alias clockIcon: clock
    readonly property alias mediaIcon: mediaReveal
    readonly property alias inboxIcon: inboxReveal
    readonly property alias devicesIcon: devicesModule
    readonly property alias fileJobsIcon: fileJobsModule
    readonly property alias vpnIcon: vpnModule
    readonly property alias wifiIcon: network
    readonly property alias soundIcon: sound
    readonly property alias bluetoothIcon: bt
    readonly property alias batteryIcon: batteryModule
    readonly property alias strip: workspaces
    readonly property real mediaCentre: start.x + mediaReveal.x + mediaReveal.width / 2
    readonly property real wifiCentre: end.x + network.x + network.width / 2

    color: Theme.bg

    function has(topic: string): bool {
        return Core.catalog.indexOf(topic) >= 0
    }

    Topic { id: slotsTopic; name: "hypr.bar/" + face.connector }
    Topic { id: mediaTopic; name: "media.now" }
    Topic { id: claudeTopic; name: "claude.summary" }
    Topic { id: sessionsTopic; name: "claude.sessions" }
    Topic { id: wifi; name: "wifi.bar" }
    Topic { id: bluetooth; name: "bluetooth.bar" }
    Topic { id: batteryTopic; name: "power.battery" }
    Topic { id: awakeTopic; name: "power.awake" }
    Topic { id: recordTopic; name: "record" }
    Topic { id: audio; name: face.has("audio") ? "audio" : "" }
    Topic { id: vpn; name: face.has("vpn") ? "vpn" : "" }
    Topic { id: linkBar; name: face.has("link.bar") ? "link.bar" : "" }
    Topic { id: fileJobs; name: face.has("fileops.summary") ? "fileops.summary" : "" }
    Topic { id: inboxTopic; name: face.has("inbox.bar") ? "inbox.bar" : "" }

    HoverHandler {
        onPointChanged: Shell.setPointer(face.output, point.position.x)
    }

    Row {
        id: start
        x: Tokens.barSide
        height: parent.height
        spacing: Tokens.controlGap

        BarModule {
            id: logo
            anchors.verticalCenter: parent.verticalCenter
            status: false
            padding: 4
            glyph: Tokens.glyphBarLogo
            glyphSize: 18
            tooltip: "Notifications"
            leftClick: () => Shell.dispatch("toggle", "notifications")
        }

        ClaudeModule {
            id: claudeReveal
            anchors.verticalCenter: parent.verticalCenter
            summary: claudeTopic
            sessions: sessionsTopic
        }

        ClockModule {
            id: clock
            anchors.verticalCenter: parent.verticalCenter
        }

        MediaModule {
            id: mediaReveal
            anchors.verticalCenter: parent.verticalCenter
            media: mediaTopic
            locked: face.locked
        }
    }

    Workspaces {
        id: workspaces
        height: parent.height
        x: Math.max(start.x + start.width, Math.min((parent.width - width) / 2, end.x - width))
        width: implicitWidth
        slots: slotsTopic.rows
        onPick: num => Core.call("hypr.focus_workspace", { num: num })
    }

    Row {
        id: end
        x: parent.width - Tokens.barSide - width
        height: parent.height
        spacing: Tokens.controlGap
        layoutDirection: Qt.LeftToRight

        RecordingPill {
            anchors.verticalCenter: parent.verticalCenter
            record: recordTopic
        }

        InboxModule {
            id: inboxReveal
            anchors.verticalCenter: parent.verticalCenter
            inbox: inboxTopic
        }

        Loader {
            id: fileJobsModule
            anchors.verticalCenter: parent.verticalCenter
            active: (fileJobs.data.active ?? 0) > 0 || !!fileJobs.data.asking || (fileJobs.data.troubled ?? 0) > 0
            visible: active
            sourceComponent: FileJobsModule { summary: fileJobs.data }
        }

        Loader {
            id: devicesModule
            anchors.verticalCenter: parent.verticalCenter
            active: linkBar.data.glyph !== undefined
            visible: active
            sourceComponent: DevicesModule { link: linkBar.data }
        }

        BarModule {
            id: vpnModule
            anchors.verticalCenter: parent.verticalCenter
            readonly property var vpnState: vpn.data.bar ?? null
            visible: vpnState !== null
            glyph: vpnState ? (vpnState.glyph ?? "") : ""
            tooltip: vpnState ? (vpnState.tooltip ?? "") : ""
            glyphColor: {
                const c = vpnState ? (vpnState.class ?? "off") : "off"
                return c === "wait" ? Theme.yellow : c === "blocked" ? Theme.red
                     : c === "off" ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha) : Theme.fg
            }
            leftClick: () => Shell.dispatch("toggle", "vpn")
            middleClick: () => Core.call("vpn.toggle")
        }

        BarModule {
            id: network
            anchors.verticalCenter: parent.verticalCenter
            glyph: wifi.data.glyph ?? ""
            tooltip: wifi.data.tooltip ?? ""
            leftClick: () => Shell.dispatch("toggle", "wifi")
        }

        BarModule {
            id: sound
            anchors.verticalCenter: parent.verticalCenter
            glyph: (audio.data.ready ?? false) ? (audio.data.bar?.glyph ?? "") : ""
            tooltip: (audio.data.ready ?? false) ? (audio.data.bar?.tooltip ?? "") : ""
            leftClick: () => Shell.dispatch("toggle", "sound")
            rightClick: () => Core.call("audio.toggle_mute", { kind: "sink" })
            wheelStep: direction => Core.send("osd.volume", { step: direction > 0 ? "down" : "up" })
        }

        BarModule {
            id: bt
            anchors.verticalCenter: parent.verticalCenter
            glyph: bluetooth.data.glyph ?? ""
            tooltip: bluetooth.data.tooltip ?? ""
            leftClick: () => Shell.dispatch("toggle", "bluetooth")
        }

        BarModule {
            id: cpu
            anchors.verticalCenter: parent.verticalCenter
            glyph: Tokens.glyphCpu
            onEntered: Core.call("power.cpu_now", {}, (ok, data) => {
                if (ok && data)
                    cpu.tooltip = data.text ?? ""
            })
            onExited: cpu.tooltip = ""
            leftClick: () => Launch.call("spawn.cmd", { argv: ["btop"], terminal: true })
        }

        BatteryModule {
            id: batteryModule
            anchors.verticalCenter: parent.verticalCenter
            battery: batteryTopic
            awake: awakeTopic
        }
    }
}
