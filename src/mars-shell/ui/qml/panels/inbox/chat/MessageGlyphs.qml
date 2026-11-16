pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    readonly property var kinds: ({
        image: "\u{F02E9}", video: "\u{F0567}", voice: "\u{F036C}", audio: "\u{F0387}", document: "\u{F0219}",
        sticker: "\u{F0785}", location: "\u{F034E}", contact: "\u{F0004}", poll: "\u{F0756}", call: "\u{F03F2}",
        deleted: "\u{F073A}", once: "\u{F0209}"
    })
    readonly property var documents: ({
        pdf: "\u{F0226}", sheet: "\u{F021B}", slides: "\u{F0227}", archive: "\u{F05C4}", text: "\u{F0219}",
        file: "\u{F0214}"
    })
}
