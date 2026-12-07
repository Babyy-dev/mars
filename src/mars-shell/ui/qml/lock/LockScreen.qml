pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: lock

    readonly property string name: "lock"
    readonly property bool held: SessionLock.held
    property list<LockSurface> surfaces: []
    property list<LockFace> veilFaces: []
    property bool veiled: false
    property int veilsDrawn: 0
    property bool following: false
    property bool coverWaiting: false
    property real grabbedAt: 0
    property bool leaving: false
    property string failure: ""
    property string secret: ""
    property int failures: 0
    property bool checking: false
    property bool fingerMatched: false
    readonly property bool fingerWaiting: unlockTopic.data.state === "waiting"
    readonly property bool fingerReading: fingerWaiting && unlockTopic.data.reading === true
    readonly property real stretchGive: 0.55
    readonly property bool barTimeAway: veiled && veilsDrawn > 0
    readonly property bool compositorLocked: !!sessionTopic.data.compositor_locked
    readonly property bool musicPlaying: (nowTopic.data.title ?? "") !== ""
                                         && (nowTopic.data.status === "Playing" || nowTopic.data.status === "Paused")

    signal refused()

    function make(): void {}
    function open(args: var): void {
        if (args.indexOf("now") >= 0)
            lockNow()
        else
            cover()
    }
    function toggle(args: var): void { cover() }
    function close(): void {}

    function cover(): void {
        if (held || leaving)
            return
        if (!SessionLock.allowed) {
            SessionLock.lock()
            return
        }
        following = false
        showVeils(0)
        coverWaiting = true
        coverOnceDrawn()
    }

    function coverOnceDrawn(): void {
        if (!coverWaiting || veilFaces.length === 0 || veilsDrawn < veilFaces.length)
            return
        coverWaiting = false
        for (const face of veilFaces)
            face.release(1, 0)
    }

    function lockNow(): void {
        if (held)
            return
        following = false
        coverWaiting = false
        leaving = false
        SessionLock.lock()
    }

    function uncover(): void {
        following = false
        coverWaiting = false
        for (const face of veilFaces)
            face.release(0, 0)
    }

    function showVeils(at: real): void {
        if (veiled)
            return
        for (const face of veilFaces)
            face.follow(at)
        veilsDrawn = 0
        veiled = true
    }

    function barTimeOn(output: string): rect {
        const span = Shell.iconSpan(output, "calendar")
        if (span.width === undefined)
            return Qt.rect(0, 0, 0, 0)
        const right = span.left + span.width - Tokens.barTextInset
        return Qt.rect(right - barText.advanceWidth, (Tokens.barHeight - Tokens.barModuleHeight) / 2,
                       barDigits.advanceWidth, Tokens.barModuleHeight)
    }

    function stretched(progress: real): real {
        if (progress <= 1)
            return Math.max(0, progress)
        const give = Tokens.lockStretch
        const past = progress - 1
        return 1 + give * (1 - 1 / (past * stretchGive / give + 1))
    }

    function fingersMoved(fingers: var): void {
        if (!fingers)
            return
        const progress = stretched(grabbedAt - fingers.travel / Tokens.lockTravelMm)
        if (fingers.phase === "end") {
            if (following)
                letGo(progress, -(fingers.speed ?? 0))
            following = false
            return
        }
        if (!following && !swipeLocks(fingers))
            return
        if (!following) {
            following = true
            coverWaiting = false
            grabbedAt = veiled && veilFaces.length > 0 ? veilFaces[0].coverValue : 0
            showVeils(0)
        }
        for (const face of veilFaces)
            face.follow(stretched(grabbedAt - fingers.travel / Tokens.lockTravelMm))
    }

    function swipeLocks(fingers: var): bool {
        return fingers.fingers === 4 && fingers.super === true && fingers.travel < 0 && !held && !leaving
    }

    function letGo(progress: real, downSpeed: real): void {
        const flick = Tokens.lockFlickMmS
        const commits = downSpeed > flick || (progress >= Tokens.lockCommitAt && downSpeed > -flick)
        for (const face of veilFaces)
            face.release(commits ? 1 : 0, downSpeed / Tokens.lockTravelMm)
    }

    function veilCovered(): void {
        if (!held && !leaving && !following)
            SessionLock.lock()
    }

    function veilUncovered(): void {
        if (following)
            return
        veiled = false
        leaving = false
    }

    function veilDrawn(): void {
        veilsDrawn += 1
        coverOnceDrawn()
        if (leaving && held && veilsDrawn >= veilFaces.length)
            SessionLock.unlock()
    }

    function leave(): void {
        if (leaving || !held)
            return
        leaving = true
        if (Shell.outputs.length === 0) {
            SessionLock.unlock()
            return
        }
        showVeils(1)
    }

    function stageMoved(): void {
        if (SessionLock.stage === SessionLock.Locked && !leaving)
            veiled = false
        if (!held && leaving)
            uncover()
    }

    function check(password: string): void {
        checking = true
        Core.call("lock.check", { secret: password }, (ok, data) => {
            checking = false
            if (ok) {
                leave()
                return
            }
            missed(data?.msg ?? qsTr("Authentication failed"))
            secret = ""
        })
    }

    function missed(message: string): void {
        failures += 1
        failure = qsTr("%1 (%2)").arg(message).arg(failures)
        refused()
    }

    onHeldChanged: {
        Shell.setShown("lock", held)
        Shell.setShown("unlock", held)
        secret = ""
        failure = ""
        failures = 0
        checking = false
        fingerMatched = false
    }
    onBarTimeAwayChanged: Shell.setShown("lockveil", barTimeAway)
    onCompositorLockedChanged: if (compositorLocked && !held) lockNow()

    property TextMetrics barDigits: TextMetrics {
        font.family: Tokens.fontText
        font.pixelSize: Tokens.barText
        font.weight: Tokens.weight
        font.features: { "tnum": 1 }
        text: Clock.format(Format.clockPattern, Clock.minute)
    }
    property TextMetrics barText: TextMetrics {
        font: lock.barDigits.font
        text: Format.barClock(Clock.minute)
    }

    property Connections stages: Connections {
        target: SessionLock
        function onStageChanged() { lock.stageMoved() }
        function onRefused() { lock.uncover() }
    }

    property Topic rise: Topic { name: SessionLock.allowed ? "gesture.rise" : "" }
    property Connections rising: Connections {
        target: lock.rise
        function onChanged() { lock.fingersMoved(lock.rise.value) }
    }

    property Topic sessionTopic: Topic { name: "session" }
    property Topic wallpaperTopic: Topic { name: "wallpaper" }
    property Topic claudeTopic: Topic { name: lock.held || lock.veiled ? "claude.summary" : "" }
    property Topic nowTopic: Topic { name: lock.held || lock.veiled ? "media.now" : "" }
    property Topic unlockTopic: Topic { name: lock.held ? "fingerprint.unlock" : "" }
    property Topic fingerEvents: Topic {
        name: lock.held ? "fingerprint.events" : ""
        onEvent: (name, data) => {
            if (name === "fingerprint.matched") {
                lock.fingerMatched = true
                lock.leave()
            } else if (name === "fingerprint.missed") {
                lock.missed(data?.message ?? "")
            }
        }
    }

    property Instantiator faces: Instantiator {
        model: Shell.outputs
        delegate: LockSurface {
            id: surface

            required property string modelData
            required property int index
            output: modelData

            LockFace {
                id: face
                width: surface.width
                height: surface.height
                output: surface.modelData
                startAt: 1
                takesTyping: true
                leaving: lock.leaving
                wallpaper: lock.wallpaperTopic.data
                busyText: lock.claudeTopic.data.busy_text ?? ""
                failure: lock.failure
                secret: lock.secret
                checking: lock.checking
                fingerWaiting: lock.fingerWaiting
                fingerReading: lock.fingerReading
                fingerMatched: lock.fingerMatched
                music: surface.index === 0 && lock.musicPlaying
                onEntered: secret => lock.check(secret)
                onEdited: typed => lock.secret = typed

                LockNowBar {
                    active: face.music
                    width: surface.width
                    height: surface.height
                }

                Connections {
                    target: lock
                    function onRefused() { face.shake() }
                }
            }
        }
        onObjectAdded: (index, object) => lock.surfaces.push(object as LockSurface)
        onObjectRemoved: (index, object) => lock.surfaces = Array.from(lock.surfaces).filter(s => s !== object)
    }

    property Instantiator bareCovers: Instantiator {
        model: Shell.bareOutputs
        delegate: LockSurface {
            required property string modelData
            output: modelData
        }
    }

    property Instantiator veils: Instantiator {
        model: Shell.outputs
        delegate: LayerSurface {
            id: veil

            required property string modelData
            required property int index
            property bool drawn: false

            name: "lockveil"
            output: modelData
            layer: LayerSurface.Overlay
            anchors: LayerSurface.AnchorTop | LayerSurface.AnchorBottom | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
            exclusiveZone: -1
            keyboard: LayerSurface.KeyboardNone
            inputTransparent: true
            shown: lock.veiled
            onShownChanged: {
                drawn = false
                if (shown)
                    veilFace.barTime = lock.barTimeOn(veil.modelData)
            }

            LockFace {
                id: veilFace
                output: veil.modelData
                width: veil.width
                height: veil.height
                wallpaper: lock.wallpaperTopic.data
                busyText: lock.claudeTopic.data.busy_text ?? ""
                music: veil.index === 0 && lock.musicPlaying
                onCovered: lock.veilCovered()
                onUncovered: lock.veilUncovered()
                Component.onCompleted: lock.veilFaces.push(veilFace)
                Component.onDestruction: lock.veilFaces = Array.from(lock.veilFaces).filter(f => f !== veilFace)

                LockNowBar {
                    active: veilFace.music
                    width: veil.width
                    height: veil.height
                }
            }

            property Connections swaps: Connections {
                target: veil.window
                enabled: veil.shown && !veil.drawn
                function onFrameSwapped() {
                    veil.drawn = true
                    lock.veilDrawn()
                }
            }
        }
    }
}
