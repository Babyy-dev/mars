import QtQuick

Item {
    id: shake

    readonly property real offset: wobble.value

    function play(): void {
        wobble.jump(0)
        wobble.speed = Tokens.shakeKick
    }

    Spring { id: wobble; feel: Feels.wobble }
}
