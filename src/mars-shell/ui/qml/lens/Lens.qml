pragma ComponentBehavior: Bound
import QtQuick

LayerSurface {
    id: panel

    property bool isOpen: false
    property string shotPath
    property string shotOutput
    property real shotWidth
    property real shotHeight
    property string mode: "circle"
    property int opening: 0
    property string waitingAct: ""
    readonly property var lensState: topic.data
    readonly property var words: wordsTopic.data.words ?? []
    readonly property var codes: codesTopic.data.codes ?? []
    readonly property var selection: lensState.selection ?? null
    readonly property var translation: lensState.translation ?? null
    readonly property string overlayState: overlayTopic.data.state ?? "off"
    readonly property var laidOver: overlayTopic.data.items ?? []
    readonly property bool overlayOn: overlayState !== "off"
    readonly property string screenError: lensState.screenError ?? ""
    readonly property bool screenReading: isOpen && (lensState.screen ?? "reading") === "reading"
    readonly property bool waitingForWords: screenReading && (mode === "text" || picks.tapHeld)
    readonly property var languages: lensState.languages ?? []
    readonly property string languageCode: lensState.language ?? "en"
    readonly property int languageIndex: Math.max(0, languages.findIndex(l => l.code === languageCode))
    readonly property string languageName: languages.length ? languages[languageIndex].name : "English"
    readonly property string translationText: translation && translation.state === "done" ? translation.text : ""
    readonly property bool sheetUp: picks.chosen
    readonly property bool busy: waitingForWords || overlayState === "waiting" || overlayState === "working"
                                 || (selection !== null && selection.reading) || (translation !== null && translation.state === "working")
    readonly property alias keys: keyHandling
    readonly property int sheetWidest: 860
    readonly property int edge: 16
    readonly property int topLimit: 84
    readonly property int sheetGap: 28
    readonly property int topRoom: 50
    readonly property int footRoom: 110
    readonly property int noteMs: 4000
    signal gone()

    name: "lens"
    layer: LayerSurface.Overlay
    anchors: LayerSurface.AnchorTop | LayerSurface.AnchorBottom | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
    exclusiveZone: -1
    keyboard: LayerSurface.KeyboardExclusive
    lowLatency: true
    output: Shell.pinnedOutput !== "" ? Shell.pinnedOutput : shotOutput

    function toggle(a: var): void { isOpen ? close() : open(a) }
    function open(a: var): void {
        if (isOpen)
            return
        isOpen = true
        const asked = ++opening
        Core.call("lens.open", {}, (ok, shot) => {
            if (!panel.isOpen || asked !== panel.opening)
                return
            if (!ok) {
                panel.close()
                return
            }
            panel.shotOutput = shot.output
            panel.shotWidth = shot.width
            panel.shotHeight = shot.height
            panel.shotPath = shot.path
        })
    }
    function frozenReady(): void {
        if (!isOpen || shown)
            return
        shown = true
        Shell.setShown(name, true)
        view.freeze()
        focusCanvas()
    }
    function close(): void {
        if (!isOpen)
            return
        isOpen = false
        shown = false
        Shell.setShown(name, false)
        Core.call("lens.close", {}, Core.logged("lens: close"))
        shotPath = ""
        mode = "circle"
        waitingAct = ""
        picks.reset()
        toast.shown = false
        searchPill.field.clear()
        gone()
    }
    function focusCanvas(): void { scope.forceActiveFocus() }

    function regionChosen(r: rect): void {
        Core.call("lens.select", { x: r.x, y: r.y, w: r.width, h: r.height }, Core.logged("lens: select"))
    }
    function cleared(): void { Core.call("lens.clear", {}, Core.logged("lens: clear")) }
    function setMode(m: string): void { mode = m }
    function translateScreen(on: bool): void {
        translateScreenInto(on ? languageCode : "")
    }
    function translateScreenInto(code: string): void {
        Core.call("lens.translate_screen", code !== "" ? { language: code } : {}, Core.logged("lens: translate screen"))
    }
    function translateInto(code: string): void {
        const text = sheet.text.trim()
        if (text !== "")
            Core.call("lens.translate", { text: text, language: code }, Core.logged("lens: translate"))
    }
    function cycleLanguage(step: int): void {
        if (!languages.length)
            return
        const next = languages[(languageIndex + step + languages.length) % languages.length]
        Core.call("lens.language", { code: next.code }, Core.logged("lens: language"))
        toast.say(`Translate into ${next.name}`, Tokens.copiedMs)
        if (overlayOn)
            translateScreenInto(next.code)
        if (sheetUp && translation !== null)
            translateInto(next.code)
    }
    function typeIntoSearch(text: string): void {
        searchPill.field.focusField()
        searchPill.field.setText(searchPill.field.text + text)
    }
    function finish(verb: string, args: var): void {
        Core.call(verb, args, Core.logged(`lens: ${verb}`))
        close()
    }
    function searchTyped(text: string): void {
        if (text !== "")
            finish("lens.search", { text: text })
    }
    function sheetQuery(text: string): void {
        if (text !== "")
            finish("lens.search", { text: text })
        else
            act("lens")
    }
    function actOnSelection(name: string, text: string): void {
        const query = sheet.query.trim() || text
        if (name === "copy" && text !== "")
            finish("lens.copy", { text: text })
        else if (name === "copy-translation" && translationText !== "")
            finish("lens.copy", { text: translationText })
        else if (name === "search")
            query !== "" ? finish("lens.search", { text: query }) : act("lens")
        else if (name === "translate" && text !== "")
            translateInto(languageCode)
        else if (name === "lang+" || name === "lang-")
            cycleLanguage(name === "lang+" ? 1 : -1)
        else if (name === "image" || name === "save" || name === "lens")
            finish({ image: "lens.copy_image", save: "lens.save", lens: "lens.image_search" }[name], {})
    }
    function act(name: string): void {
        if (picks.syncing) {
            waitingAct = name
            return
        }
        if (name.startsWith("open:"))
            finish("lens.open_link", { url: name.slice(5) })
        else if (name.startsWith("copy:"))
            finish("lens.copy", { text: name.slice(5) })
        else if (selection !== null)
            actOnSelection(name, sheet.text.trim())
    }

    function panFor(sheetHeight: real): real {
        if (!sheetUp)
            return 0
        const box = picks.boxed ? picks.box : picks.pickedBox()
        const k = view.k
        const top = box.y * k + height * (1 - k) / 2
        const bottom = (box.y + box.height) * k + height * (1 - k) / 2
        const pan = Math.max(Math.min(0, height - sheetHeight - sheetGap - bottom), topLimit + topRoom - top)
        return Math.min(0, pan)
    }

    onScreenReadingChanged: if (!screenReading) picks.releaseHeldTap()

    Topic {
        id: topic
        name: "lens"
        onEvent: (name, data) => {
            if (name === "lens.note")
                toast.say(data.text, panel.noteMs)
        }
    }
    Topic { id: wordsTopic; name: "lens.words" }
    Topic { id: codesTopic; name: "lens.codes" }
    Topic { id: overlayTopic; name: "lens.overlay" }
    Connections {
        target: picks
        function onSyncingChanged(): void {
            if (picks.syncing || panel.waitingAct === "")
                return
            const name = panel.waitingAct
            panel.waitingAct = ""
            panel.act(name)
        }
    }
    Choice { id: picks; lens: panel }
    LensKeys { id: keyHandling; lens: panel; choice: picks }

    FocusScope {
        id: scope
        width: panel.width
        height: panel.height
        focus: true
        Keys.onPressed: event => keyHandling.pressed(event, false)

        LensCanvas {
            id: view
            anchors.fill: parent
            lens: panel
            choice: picks
            panTarget: panel.panFor(sheet.cardHeight)
        }
        LensPointer {
            objectName: "lens.canvas"
            anchors.fill: parent
            lens: panel
            choice: picks
            canvas: view
        }

        Repeater {
            model: panel.codes
            CodeChip {
                required property var modelData
                lens: panel
                code: modelData
                around: view.toView(Qt.rect(modelData.x, modelData.y, modelData.w, modelData.h))
                shown: panel.shown && !picks.chosen
            }
        }

        ContextPill {
            lens: panel
            around: view.toView(picks.boxed ? picks.boxShown : picks.pickedBox())
            choices: picks.picked ? ["Copy", "Translate", "Search"] : picks.boxed && picks.wordsIn(picks.box).length ? ["Select text"] : []
            shown: choices.length > 0
            onChose: name => name === "Select text" ? picks.selectTextInBox() : panel.act(name.toLowerCase())
        }

        TopBar {
            id: topBar
            lens: panel
            x: 26
            y: 22
            width: panel.width - 2 * x
            shown: panel.shown
        }
        SearchPill {
            id: searchPill
            lens: panel
            x: (panel.width - width) / 2
            y: panel.height - height - 30
            shown: panel.shown && !picks.chosen
        }
        ResultsSheet {
            id: sheet
            lens: panel
            sheetWidth: Math.min(panel.sheetWidest, panel.width - 2 * panel.edge)
            x: (panel.width - width) / 2
            y: panel.height - cardHeight
            shown: panel.shown && picks.chosen
        }
        LensToast {
            id: toast
            x: (panel.width - width) / 2
            y: panel.topLimit
        }
    }
}
