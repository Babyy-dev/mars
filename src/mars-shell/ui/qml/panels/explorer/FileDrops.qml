pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: drops

    property var drives: []
    property string packedIn: ""
    signal failed(string message)

    function driveOf(path: string): string {
        let best = ""
        for (const drive of drives) {
            const top = drive.path ?? ""
            if (top !== "" && top.length > best.length && (path === top || path.startsWith(top + "/")))
                best = top
        }
        return best
    }
    function parentOf(path: string): string {
        const cut = path.lastIndexOf("/")
        return cut > 0 ? path.slice(0, cut) : "/"
    }
    function pathsOf(drag: var): list<string> {
        return Array.from(drag.urls ?? []).map(url => Shell.localPath(url)).filter(path => path !== "")
    }
    function actionFor(drag: var, into: string): string {
        const paths = pathsOf(drag)
        const copyOnly = drag.source !== null && drag.supportedActions === Qt.CopyAction
        if (into === "trash:")
            return paths.length > 0 && !copyOnly ? "trash" : ""
        if (paths.length === 0 || paths.some(path => into === path || into.startsWith(path + "/")))
            return ""
        if (packedIn !== "" && (into === packedIn || into.startsWith(packedIn + "/")))
            return paths.some(path => path.startsWith(packedIn + "/")) ? "" : "copy"
        const ours = drag.source !== null
        const action = ours && (copyOnly || drag.proposedAction === Qt.CopyAction) ? "copy"
                     : drag.proposedAction === Qt.MoveAction ? "move"
                     : !ours ? "copy"
                     : paths.every(path => driveOf(path) === driveOf(into)) ? "move" : "copy"
        return action === "move" && paths.every(path => parentOf(path) === into) ? "" : action
    }
    function run(verb: string, args: var): void {
        Core.call(verb, args, (ok, reply) => {
            if (!ok)
                drops.failed(reply.msg ?? reply.code ?? "")
        })
    }
    function drop(drop: var, into: string, window: string): void {
        const action = actionFor(drop, into)
        if (action === "")
            return
        drop.accept(action === "copy" ? Qt.CopyAction : Qt.MoveAction)
        if (action === "trash")
            run("fileops.trash", { paths: pathsOf(drop), window: window })
        else
            run(`fileops.${action}`, { sources: pathsOf(drop), into: into, window: window })
    }
}
