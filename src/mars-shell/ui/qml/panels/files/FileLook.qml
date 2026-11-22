pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: fileLook

    property var file: null
    property bool wanted: false
    readonly property string path: wanted ? file?.path ?? "" : ""
    property var details: null
    property string peek: ""
    property string page: ""
    readonly property string dimensions: details?.width ? `${details.width} × ${details.height}` : ""

    function pictured(row: var): var {
        return page !== "" && row?.path === path ? Object.assign({}, row, { thumb: page }) : row
    }

    onPathChanged: {
        details = null
        peek = ""
        page = ""
        if (path === "")
            return
        const asked = path
        Core.call("files.details", { path: asked }, (ok, reply) => { if (ok && fileLook.path === asked) fileLook.details = reply })
        if (file.kind === "text" || file.kind === "code")
            Core.call("files.peek", { path: asked }, (ok, reply) => { if (ok && fileLook.path === asked) fileLook.peek = reply.text })
        if (file.kind === "pdf")
            Core.call("files.page", { path: asked }, (ok, reply) => { if (ok && fileLook.path === asked) fileLook.page = reply.picture })
    }
}
