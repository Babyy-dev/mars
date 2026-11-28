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
    property string peek: ""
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
        Core.call("files.peek", { path: from }, (ok, reply) => { if (ok && fileLook.path === asked) fileLook.peek = reply.text })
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

    onPathChanged: {
        details = null
        peek = ""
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
