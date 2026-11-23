pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    function urlsOf(drop: DragEvent): list<string> {
        return drop.hasUrls ? drop.urls.map(url => url.toString()) : []
    }
    function sendArgs(key: string, drop: DragEvent): var {
        const urls = urlsOf(drop)
        return urls.length > 0 ? { key: key, urls: urls } : { key: key, text: drop.text }
    }
    function makeTransfer(drop: DragEvent): bool {
        return urlsOf(drop).some(url => url.startsWith("file://")) || drop.formats.some(format => format.startsWith("image/"))
    }
}
