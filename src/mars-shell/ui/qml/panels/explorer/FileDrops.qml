pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: drops

    required property FileBrowser browser
    property var drives: []
    property var trashes: []
    property string packedIn: ""
    signal trashStarted(string job)

    function driveOf(path: string): string {
        let best = ""
        for (const drive of drives) {
            const top = drive.path ?? ""
            if (top.length > best.length && Shell.pathWithin(path, top))
                best = top
        }
        return best
    }
    function touchesATrash(path: string): bool {
        return trashes.some(trash => Shell.pathWithin(path, trash.path) || Shell.pathWithin(trash.path, path))
    }
    function pathsOf(drag: var): list<string> {
        return Array.from(drag.urls ?? []).map(url => Shell.localPath(url)).filter(path => path !== "")
    }
    function actionFor(drag: var, into: string): string {
        const paths = pathsOf(drag)
        const copyOnly = drag.source !== null && drag.supportedActions === Qt.CopyAction
        if (into === "trash:")
            return paths.length > 0 && !copyOnly && !paths.some(path => touchesATrash(path)) ? "trash" : ""
        if (paths.length === 0 || paths.some(path => Shell.pathWithin(into, path)))
            return ""
        if (Shell.pathWithin(into, packedIn))
            return paths.some(path => Shell.pathWithin(path, packedIn)) ? "" : "copy"
        const ours = drag.source !== null
        const action = ours && (copyOnly || drag.proposedAction === Qt.CopyAction) ? "copy"
                     : drag.proposedAction === Qt.MoveAction ? "move"
                     : !ours ? "copy"
                     : paths.every(path => driveOf(path) === driveOf(into)) ? "move" : "copy"
        return action === "move" && paths.every(path => Shell.parentPath(path) === into) ? "" : action
    }
    function drop(drop: var, into: string, window: string): void {
        const action = actionFor(drop, into)
        if (action === "")
            return
        drop.accept(action === "copy" ? Qt.CopyAction : Qt.MoveAction)
        if (action === "trash")
            browser.run("fileops.trash", { paths: pathsOf(drop), window: window }, started => drops.trashStarted(started.job))
        else
            browser.run(`fileops.${action}`, { sources: pathsOf(drop), into: into, window: window }, null)
    }
}
