pragma Singleton
import QtQuick

QtObject {
    id: storeShots

    property var landed: ({})

    function pathOf(url: string): string {
        return landed[url]?.path ?? ""
    }
    function failed(url: string): bool {
        return landed[url]?.failed ?? false
    }
    function fetch(url: string): void {
        if (url === "" || pathOf(url) !== "")
            return
        Core.call("store.shot", { url: url }, (ok, reply) => {
            const landing = ok ? { path: reply.path } : { failed: true }
            storeShots.landed = Object.assign({}, storeShots.landed, { [url]: landing })
        })
    }
}
