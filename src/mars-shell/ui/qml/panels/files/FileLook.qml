pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: fileLook

    property var file: null
    property bool wanted: false
    property bool packed: false
    readonly property string path: wanted ? file?.path ?? "" : ""
    property string source: ""
    property var details: null
    property bool whole: false
    property string peek: ""
    property bool peekWhole: false
    property bool peekMore: false
    property bool markdown: false
    property string page: ""
    property bool peeking: false
    readonly property string kind: details?.kind ?? file?.kind ?? ""
    readonly property bool plays: source !== "" && (kind === "video" || kind === "audio")
    readonly property var photo: details?.photo ?? null
    readonly property string dimensions: details?.width ? `${details.width} × ${details.height}` : ""

    function pictured(row: var): var {
        if (path === "" || row?.path !== path)
            return row
        const shown = source !== "" && source !== path ? { path: source } : {}
        if (page !== "")
            shown.thumb = page
        if (details?.animated)
            shown.animated = true
        return Object.keys(shown).length > 0 ? Object.assign({}, row, shown) : row
    }
    function unpackable(row: var): bool {
        return row.image === true || row.textual === true || row.kind === "pdf"
    }
    function readPeek(asked: string, from: string): void {
        if (peeking)
            return
        peeking = true
        askPeek(asked, from)
    }
    function askPeek(asked: string, from: string): void {
        const wholeAsked = whole
        Core.call("files.peek", { path: from, whole: wholeAsked }, (ok, reply) => {
            if (!ok || fileLook.path !== asked || (fileLook.peekWhole && !wholeAsked))
                return
            fileLook.markdown = reply.markdown
            fileLook.peek = reply.text
            fileLook.peekMore = reply.more
            fileLook.peekWhole = wholeAsked
        })
    }
    function openLink(link: string): void {
        const folder = source.slice(0, source.lastIndexOf("/") + 1)
        const target = /^[a-z][a-z0-9+.-]*:/i.test(link) ? link : "file://" + folder + link
        Launch.call("spawn.open", { uri: target }, Core.logged("files: open a link"))
    }
    function readPage(asked: string, from: string): void {
        Core.call("files.page", { path: from }, (ok, reply) => { if (ok && fileLook.path === asked) fileLook.page = reply.picture })
    }
    function read(asked: string, from: string): void {
        source = from
        Core.call("files.details", { path: from }, (ok, reply) => {
            if (!ok || fileLook.path !== asked)
                return
            fileLook.details = reply
            if (reply.textual)
                fileLook.readPeek(asked, from)
            else if (reply.kind === "pdf" && fileLook.file.kind !== "pdf")
                fileLook.readPage(asked, from)
        })
        if (file.textual)
            readPeek(asked, from)
        if (file.kind === "pdf")
            readPage(asked, from)
    }

    onWholeChanged: {
        if (whole && peeking && !peekWhole)
            askPeek(path, source)
    }
    onPathChanged: {
        details = null
        peek = ""
        peekWhole = false
        peekMore = false
        markdown = false
        page = ""
        source = ""
        peeking = false
        if (path === "")
            return
        const asked = path
        if (!packed)
            read(asked, asked)
        else if (unpackable(file))
            Core.call("files.unpack", { path: asked, preview: true }, (ok, reply) => { if (ok && fileLook.path === asked) fileLook.read(asked, reply.path) })
    }
}
