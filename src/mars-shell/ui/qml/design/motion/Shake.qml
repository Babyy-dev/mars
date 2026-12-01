import QtQuick

Item {
    id: shake

    property real kick: Tokens.shakeKick
    readonly property real offset: wobble.value

    function play(): void {
        wobble.jump(0)
        wobble.speed = kick
    }

    Spring { id: wobble; feel: Tokens.springy(Feels.wobble) }
}
