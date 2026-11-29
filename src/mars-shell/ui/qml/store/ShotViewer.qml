pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: viewer

    required property Item covered
    property string appName
    property var shots: []
    property int at: -1
    property var fetched: ({})
    property bool shown: false
    property Item returnTo: null

    readonly property var current: shots[at] ?? ({})
    readonly property bool currentFailed: fetched[current.url ?? ""]?.failed ?? false

    parent: covered.parent
    x: covered.x
    y: covered.y
    width: covered.width
    height: covered.height
    visible: shown || cover.moving

    function pathOf(shot: var): string {
        return fetched[shot?.url ?? ""]?.path ?? ""
    }
    function openAt(name: string, appShots: var, index: int): void {
        appName = name
        shots = appShots
        fetched = ({})
        at = index
        shownPicture.fit()
        returnTo = Window.activeFocusItem
        shown = true
        cover.enter()
        forceActiveFocus()
        appShots.forEach(shot => viewer.fetch(shot.url))
    }
    function fetch(url: string): void {
        Core.call("store.shot", { url: url }, (ok, reply) => {
            const landed = ok ? { path: reply.path } : { failed: true }
            viewer.fetched = Object.assign({}, viewer.fetched, { [url]: landed })
        })
    }
    function close(): void {
        if (!shown)
            return
        shown = false
        cover.leave()
        returnTo?.forceActiveFocus()
    }
    function step(by: int): void {
        const next = at + by
        if (next < 0 || next >= shots.length)
            return
        at = next
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape)
            close()
        else if (event.key === Qt.Key_Left)
            stage.turn(-1)
        else if (event.key === Qt.Key_Right)
            stage.turn(1)
        else if (event.key === Qt.Key_Home)
            step(-at)
        else if (event.key === Qt.Key_End)
            step(shots.length - 1 - at)
        else
            shownPicture.zoomedByKey(event)
        event.accepted = true
    }

    BlurredCover {
        id: cover
        anchors.fill: parent
        behind: viewer.covered
        MediaStage {
            id: stage
            objectName: "store.viewer"
            anchors.fill: parent
            title: viewer.appName
            sub: viewer.shots.length > 1 ? `${viewer.at + 1} of ${viewer.shots.length}` : ""
            said: viewer.currentFailed ? "This screenshot couldn't be loaded" : ""
            at: viewer.at
            count: viewer.shots.length
            fingersTurn: viewer.shown && shownPicture.zoom <= 1
            media: shownPicture.shownRect
            strip: shotsStrip
            actions: [{ glyph: Tokens.glyphClose, tip: "Close (Escape)", then: () => viewer.close() }]
            onStepped: by => viewer.step(by)
            onScrolled: (pixels, angle, phased, at) => shownPicture.scrolled(pixels, angle, phased, at)
            onDismissed: viewer.close()
            before: ZoomableShot {
                id: beforeShot
                anchors.fill: parent
                gutter: stage.gutter
                shot: viewer.shots[viewer.at - 1] ?? ({})
                shotPath: viewer.pathOf(beforeShot.shot)
            }
            after: ZoomableShot {
                id: afterShot
                anchors.fill: parent
                gutter: stage.gutter
                shot: viewer.shots[viewer.at + 1] ?? ({})
                shotPath: viewer.pathOf(afterShot.shot)
            }
            ZoomableShot {
                id: shownPicture
                anchors.fill: parent
                gutter: stage.gutter
                shot: viewer.current
                shotPath: viewer.pathOf(viewer.current)
            }
            MediaStrip {
                id: shotsStrip
                objectName: "store.viewer.strip"
                parent: stage.stripPlace
                width: stage.width
                stills: viewer.shots.map(shot => viewer.pathOf(shot))
                at: viewer.at
                towardNext: stage.towardNext
                onPicked: index => viewer.step(index - viewer.at)
            }
        }
    }
}
