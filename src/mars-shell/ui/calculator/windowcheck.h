#pragma once

#include <QObject>
#include <memory>

std::unique_ptr<QObject> keyTableCheck();
std::unique_ptr<QObject> arrangementCheck();
std::unique_ptr<QObject> keypadCheck();
std::unique_ptr<QObject> editCheck();
std::unique_ptr<QObject> shownAnswerCheck();
std::unique_ptr<QObject> shortNumberCheck();
std::unique_ptr<QObject> echoCheck();
std::unique_ptr<QObject> entryCheck();
std::unique_ptr<QObject> matrixDraftCheck();
std::unique_ptr<QObject> variableNamingCheck();
std::unique_ptr<QObject> historyCheck();
std::unique_ptr<QObject> completionCheck();
std::unique_ptr<QObject> ratesNoteCheck();
