pragma ComponentBehavior: Bound
import QtQuick

FingerprintPrint {
    width: Tokens.printInvite
    height: Tokens.printInvite
    ink: Theme.alpha(Theme.fg, Tokens.ridgeAlpha)
    Accessible.ignored: true
}
