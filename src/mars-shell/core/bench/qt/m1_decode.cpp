#include <QByteArray>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QVariant>
#include <algorithm>
#include <cstdio>
#include <vector>

static double at(std::vector<double> &v, double q) {
    std::sort(v.begin(), v.end());
    size_t i = std::min(v.size() - 1, (size_t)(v.size() * q));
    return v[i];
}

int main(int argc, char **argv) {
    for (int a = 1; a < argc; a++) {
        QFile f(argv[a]);
        if (!f.open(QIODevice::ReadOnly)) return 1;
        QByteArray line = f.readAll().trimmed();
        std::vector<double> med, p95, p99, mx;
        for (int run = 0; run < 5; run++) {
            std::vector<double> s;
            for (int i = 0; i < 200; i++) {
                QElapsedTimer t;
                t.start();
                QVariant v = QJsonDocument::fromJson(line).toVariant();
                s.push_back(t.nsecsElapsed() / 1000.0);
                if (!v.isValid()) return 2;
            }
            med.push_back(at(s, 0.5));
            p95.push_back(at(s, 0.95));
            p99.push_back(at(s, 0.99));
            mx.push_back(*std::max_element(s.begin(), s.end()));
        }
        std::vector<double> p95c = p95, p99c = p99;
        printf("{\"case\":\"%s decode qt (%lld B)\",\"median_us\":%.1f,\"p95_us\":%.1f,\"p99_us\":%.1f,"
               "\"worst_run_p95_us\":%.1f,\"worst_run_p99_us\":%.1f,\"max_us\":%.1f}\n",
               QFileInfo(f).baseName().toUtf8().constData(), (long long)line.size(), at(med, 0.5), at(p95c, 0.5),
               at(p99c, 0.5), *std::max_element(p95.begin(), p95.end()), *std::max_element(p99.begin(), p99.end()),
               *std::max_element(mx.begin(), mx.end()));
    }
    return 0;
}
