pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: swipes

    required property Overview overview
    property string kind: ""
    property bool following: false
    readonly property Topic rise: Topic { name: "gesture.rise" }
    readonly property Connections listening: Connections {
        target: swipes.rise
        function onChanged() { swipes.moved(swipes.rise.value) }
    }

    function moved(fingers: var): void {
        if (!fingers || fingers.phase === "end") {
            if (fingers && following)
                ended(fingers.travel, fingers.speed)
            following = false
            return
        }
        if (!following) {
            following = true
            began(fingers.travel)
        }
        follow(fingers.travel)
    }

    function began(travel: real): void {
        if (!overview.isOpen) {
            kind = travel > 0 ? "open" : "shot"
            if (kind === "open")
                overview.begin(true)
        } else {
            kind = travel < 0 && overview.interactive ? "close" : ""
        }
    }

    function follow(travel: real): void {
        if (kind === "open")
            overview.track(travel / Tokens.overviewTravelMm)
        else if (kind === "close")
            overview.track(1 + travel / Tokens.overviewTravelMm)
    }

    function ended(travel: real, speed: real): void {
        const was = kind
        kind = ""
        const flick = Tokens.overviewFlickMmS
        const p = overview.progress
        if (was === "shot" && travel <= -Tokens.overviewShotMm)
            Core.call("spawn.cmd", { argv: ["mars-screenshot", "screen"] }, Core.logged("overview: screenshot"))
        else if (was === "open" && (speed > flick || (p >= Tokens.overviewOpenAt && speed > -flick)))
            overview.settle()
        else if (was === "open")
            overview.cancel(true)
        else if (was === "close" && (speed < -flick || (p <= Tokens.overviewCloseAt && speed < flick)))
            overview.cancel(true)
        else if (was === "close")
            overview.settle()
    }
}
