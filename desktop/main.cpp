// The window is a thin face over charted-cli, which does all the work.
#include <QtCore>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <unistd.h>

static QString cliPath() {
    const QString set = qEnvironmentVariable("CHARTED_CLI");
    return set.isEmpty() ? QCoreApplication::applicationDirPath() + "/charted-cli" : set;
}

class Cli : public QObject {
    Q_OBJECT
    QTemporaryDir dir;
public:
    Q_INVOKABLE void run(const QString &tag, const QStringList &args) {
        auto *p = new QProcess(this);
        connect(p, &QProcess::finished, this, [=](int code, QProcess::ExitStatus s) {
            emit done(tag, code == 0 && s == QProcess::NormalExit,
                      QString::fromUtf8(p->readAllStandardOutput()), QString::fromUtf8(p->readAllStandardError()));
            p->deleteLater();
        });
        connect(p, &QProcess::errorOccurred, this, [=](QProcess::ProcessError e) {
            if (e != QProcess::FailedToStart) return;
            emit done(tag, false, {}, "charted-cli could not be started");
            p->deleteLater();
        });
        p->start(cliPath(), args);
    }
    Q_INVOKABLE QString local(const QUrl &url) const { return url.toLocalFile(); }
    Q_INVOKABLE QString temp(const QString &name) const { return dir.filePath(name); }
    Q_INVOKABLE QUrl url(const QString &path) const { return QUrl::fromLocalFile(path); }
signals:
    void done(QString tag, bool ok, QString out, QString err);
};

int main(int argc, char **argv) {
    // "charted scan ..." and friends never open a window, so they work without a display.
    const QByteArrayList commands{"scan", "watch", "list", "text", "export", "image", "trash", "restore",
                                  "empty-trash", "languages", "words", "fix", "help", "--help", "-h"};
    if (argc > 1 && commands.contains(argv[1])) {
        QCoreApplication app(argc, argv);
        const QByteArray cli = QFile::encodeName(cliPath());
        execv(cli.constData(), argv);
        perror("charted-cli");
        return 127;
    }
    QGuiApplication app(argc, argv);
    app.setApplicationName("Charted");
    app.setDesktopFileName("charted");
    QQuickStyle::setStyle("Basic");
    Cli cli;
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("cli", &cli);
    engine.load(QUrl("qrc:/Main.qml"));
    if (engine.rootObjects().isEmpty()) return 1;
    return app.exec();
}
#include "main.moc"
