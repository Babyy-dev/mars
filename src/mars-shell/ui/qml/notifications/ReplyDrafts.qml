pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    property var texts: ({})

    function keep(id: string, text: string): void {
        if (texts[id] === text)
            return
        const kept = Object.assign({}, texts)
        kept[id] = text
        texts = kept
    }
    function drop(id: string): void {
        if (!(id in texts))
            return
        const kept = Object.assign({}, texts)
        delete kept[id]
        texts = kept
    }
}
