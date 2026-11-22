pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    readonly property var kinds: ({
        image: Tokens.glyphImage, video: Tokens.glyphVideoCall, voice: Tokens.glyphMic, audio: Tokens.glyphAudio, document: Tokens.glyphDocument,
        sticker: Tokens.glyphSticker, location: Tokens.glyphLocation, contact: Tokens.glyphContact, poll: Tokens.glyphPoll, call: Tokens.glyphVoiceCall,
        deleted: Tokens.glyphDeleted, once: Tokens.glyphHidden
    })
    readonly property var documents: ({
        pdf: Tokens.glyphPdf, sheet: Tokens.glyphSheet, slides: Tokens.glyphSlides, archive: Tokens.glyphZip, text: Tokens.glyphDocument,
        file: Tokens.glyphFile
    })
}
