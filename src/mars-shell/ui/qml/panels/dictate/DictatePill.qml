pragma ComponentBehavior: Bound
import QtQuick

VoicePill {
    id: dictatePill
    name: "dictate"
    pillState: pillTopic.data
    level: Number(levelTopic.value) || 0

    function answer(what: string): var { return Core.logged(`dictate: ${what}`) }

    onUndoAsked: (heard, meant) => Core.call("dictate.undo_learned", { heard: heard, meant: meant }, answer("undo"))
    onPointerMoved: onPill => Core.call("dictate.pointer", { on: onPill }, answer("pointer"))

    Topic { id: pillTopic; name: "dictate.pill" }
    Topic { id: levelTopic; name: "dictate.level" }
}
