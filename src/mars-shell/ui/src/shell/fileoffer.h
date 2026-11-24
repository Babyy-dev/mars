#pragma once

#include <QByteArray>
#include <QList>
#include <QString>
#include <QStringList>
#include <QVariantMap>
#include <memory>
#include <utility>

class QIODevice;
class QMimeData;

namespace fileoffer {

using Offer = QList<std::pair<QString, QByteArray>>;

Offer ofImage(const QString &path, const QByteArray &bytes);

Offer ofFiles(const QVariantMap &types, const QString &imagePath);

QByteArray bytesOf(const Offer &offer, const QString &type);

std::unique_ptr<QMimeData> mimeData(const Offer &offer);

QStringList imageTypes(const QString &path);

bool isPng(const QString &type);

QByteArray pngOf(const QString &path);

bool isOriginalType(const QString &path, const QString &type);

void streamFile(const QString &path, QIODevice &to);

QString newMark();

QString markType(const QString &mark);

}
