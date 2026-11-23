pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: away

    property bool watching: false
    property var _seen: undefined

    signal left()

    property Topic active: Topic {
        name: away.watching ? "hypr.active" : ""
        onNameChanged: away._seen = undefined
        onChanged: {
            if (!ready)
                return
            const window = data.window ?? ""
            if (away._seen === undefined) {
                away._seen = window
                return
            }
            if (window === away._seen)
                return
            away._seen = window
            if ((data.pid ?? -1) !== Shell.pid)
                away.left()
        }
    }
}
