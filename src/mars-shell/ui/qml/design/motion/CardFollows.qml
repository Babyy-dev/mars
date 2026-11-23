pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: follows

    required property Item item
    required property bool moving
    property list<Glass> cards

    onMovingChanged: follows.moving ? follows.hold() : follows.letGo()
    Component.onDestruction: follows.letGo()

    function hold(): void {
        follows.letGo()
        const around = []
        for (let holder = follows.item.parent; holder; holder = holder.parent) {
            const card = holder as Glass
            if (card) {
                card.roomsMoving += 1
                around.push(card)
            }
        }
        follows.cards = around
    }

    function letGo(): void {
        for (const card of follows.cards)
            if (card)
                card.roomsMoving -= 1
        follows.cards = []
    }
}
