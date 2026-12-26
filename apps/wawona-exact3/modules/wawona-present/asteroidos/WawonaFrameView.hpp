#pragma once

#include <QByteArray>
#include <QImage>
#include <QMutex>
#include <QQuickPaintedItem>
#include <QUrl>
#include <QWebSocket>

// App-owned native read-only Wayland frame provider. The token is passed by
// the host's credential boundary, never exposed as a QML property or URL.
class WawonaFrameView final : public QQuickPaintedItem {
    Q_OBJECT
public:
    enum class State { Disconnected, Connecting, AwaitingWelcome, AwaitingFrame, Live, Failed };
    Q_ENUM(State)
    explicit WawonaFrameView(QQuickItem *parent=nullptr);
    ~WawonaFrameView() override;
    bool openReadOnly(const QUrl &endpoint,const QString &session,const QByteArray &token);
    void closeSession();
    State state() const { return state_; }
    bool hasFrame() const;
    quint64 deliveredFrames() const { return frames_; }
    QSize frameSize() const;
    void paint(QPainter *painter) override;
signals:
    void stateChanged();
    void frameChanged();
private:
    void setState(State state);
    void resetSocket();
    void clearFrame();
    void fail();
    void receiveControl(const QString &message,quint64 epoch);
    void receiveFrame(const QByteArray &bytes,quint64 epoch);
    State state_=State::Disconnected;
    QWebSocket *socket_=nullptr;
    QString session_;
    quint64 epoch_=0;
    quint64 frames_=0;
    mutable QMutex pixelsLock_;
    QImage pixels_;
};
