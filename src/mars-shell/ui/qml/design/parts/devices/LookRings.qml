pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: rings

    property bool running: false
    property list<real> corners: [0, 0, 0, 0]
    readonly property real grown: 1 + 2 * Tokens.lookRingReach / Math.max(1, width, height)
    readonly property bool mapped: OnScreen.shown

    component Ring: RoundedBox {
        width: rings.width
        height: rings.height
        topLeftRadius: rings.corners[0]
        topRightRadius: rings.corners[1]
        bottomRightRadius: rings.corners[2]
        bottomLeftRadius: rings.corners[3]
        color: "transparent"
        border.width: Tokens.lookRingLine
        border.color: Theme.accent
    }

    Fade {
        id: shown
        width: rings.width
        height: rings.height
        current: rings.running

        Repeater {
            model: Tokens.reducedMotion ? 0 : Tokens.lookRings
            Ring {
                id: ring
                required property int index
                opacity: 0
                SequentialAnimation {
                    running: shown.visible && rings.mapped
                    PropertyAction { target: ring; property: "opacity"; value: 0 }
                    PauseAnimation { duration: ring.index * Tokens.lookRingGapMs }
                    ParallelAnimation {
                        loops: Animation.Infinite
                        ScaleAnimator {
                            target: ring
                            from: 1
                            to: rings.grown
                            duration: Tokens.lookRingMs
                            easing.type: Easing.OutCubic
                        }
                        OpacityAnimator {
                            target: ring
                            from: Tokens.lookRingAlpha
                            to: 0
                            duration: Tokens.lookRingMs
                        }
                    }
                }
            }
        }
        Ring {
            visible: Tokens.reducedMotion
            scale: (1 + rings.grown) / 2
            opacity: Tokens.lookRingStillAlpha
        }
    }
}
