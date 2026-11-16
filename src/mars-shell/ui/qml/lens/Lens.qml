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
    property int languageIndex: 0
    readonly property var lensState: topic.data
    readonly property var words: lensState.words ?? []
    readonly property var codes: lensState.codes ?? []
    readonly property var selection: lensState.selection ?? null
    readonly property var translation: lensState.translation ?? null
    readonly property string overlayState: lensState.overlay ? lensState.overlay.state : "off"
    readonly property var laidOver: overlayState === "shown" ? lensState.overlay.items : []
    readonly property bool overlayOn: overlayState !== "off"
    readonly property string screenError: lensState.screenError ?? ""
    readonly property bool screenReading: (lensState.screen ?? "reading") === "reading"
    readonly property var languages: lensState.languages ?? []
    readonly property string languageCode: languages.length ? languages[languageIndex].code : "en"
    readonly property string languageName: languages.length ? languages[languageIndex].name : "English"
    readonly property string translationText: translation && translation.state === "done" ? translation.text : ""
    readonly property bool sheetUp: picks.chosen
    readonly property bool busy: (mode === "text" && screenReading) || overlayState === "waiting" || overlayState === "working"
                                 || (selection !== null && selection.reading) || (translation !== null && translation.state === "working")
    readonly property alias keys: keyHandling
    readonly property int sheetWidest: 860
    readonly property int edge: 16
    readonly property int topLimit: 84
    readonly property int sheetGap: 28
    readonly property int topRoom: 50
    readonly property int toastMs: 2800
    readonly property int noteMs: 4000
    signal gone()

    name: "lens"
    layer: LayerSurface.Overlay
    anchors: LayerSurface.AnchorTop | LayerSurface.AnchorBottom | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
    exclusiveZone: -1
    keyboard: LayerSurface.KeyboardExclusive
    output: Shell.pinnedOutput !== "" ? Shell.pinnedOutput : shotOutput

    function toggle(a: var): void { isOpen ? close() : open(a) }
    function open(a: var): void {
        if (isOpen)
            return
        isOpen = true
        Core.call("lens.open", {}, (ok, shot) => {
            if (!panel.isOpen)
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
        languageIndex = 0
        picks.reset()
        toast.shown = false
        searchPill.field.clear()
        gone()
    }
    function focusCanvas(): void { scope.forceActiveFocus() }

    function regionChosen(r: rect): void {
        Core.call("lens.select", { x: r.x, y: r.y, w: r.width, h: r.height }, Core.logged("lens: select"))
    }
    function wordsChosen(first: int, last: int): void {
        Core.call("lens.pick", { first: first, last: last }, Core.logged("lens: pick"))
    }
    function cleared(): void { Core.call("lens.clear", {}, Core.logged("lens: clear")) }
    function setMode(m: string): void { mode = m }
    function translateScreen(on: bool): void {
        Core.call("lens.translate_screen", on ? { language: languageCode } : {}, Core.logged("lens: translate screen"))
    }
    function cycleLanguage(step: int): void {
        languageIndex = (languageIndex + step + languages.length) % Math.max(languages.length, 1)
        toast.say(`Translate into ${languageName}`, Tokens.copiedMs)
        if (overlayOn)
            translateScreen(true)
        if (sheetUp && translation !== null)
            act("translate")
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
            Core.call("lens.translate", { text: text, language: languageCode }, Core.logged("lens: translate"))
        else if (name === "lang+" || name === "lang-")
            cycleLanguage(name === "lang+" ? 1 : -1)
        else if (name === "image" || name === "save" || name === "lens")
            finish({ image: "lens.copy_image", save: "lens.save", lens: "lens.image_search" }[name], {})
    }
    function act(name: string): void {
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

    Topic {
        id: topic
        name: "lens"
        onEvent: (name, data) => {
            if (name === "lens.note")
                toast.say(data.text, panel.noteMs)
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
