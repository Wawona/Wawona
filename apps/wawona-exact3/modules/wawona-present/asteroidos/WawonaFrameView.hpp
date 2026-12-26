#pragma once

#include <QByteArray>
#include <QImage>
#include <QMutex>
#include <QQuickPaintedItem>
#include <QUrl>
#include <QWebSocket>
#include <QMouseEvent>
#include <QTouchEvent>
#include <QJsonObject>

// App-owned native Wayland frame provider, read-only until explicit pointer grant.
// The token is passed by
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
    // Explicit separately scoped native controller request; default remains read-only.
    bool requestPointerControl(const QByteArray &seatToken);
    void releasePointerControl();
    bool pointerGranted() const { return pointerLease_>0; }
    bool requestTouchControl(const QByteArray &touchToken);
    void releaseTouchControl();
    bool touchGranted() const { return touchGranted_; }
    quint64 touchEventsSent() const { return touchEvents_; }
    quint64 pointerButtonsSent() const { return pointerButtons_; }
    State state() const { return state_; }
    bool hasFrame() const;
    quint64 deliveredFrames() const { return frames_; }
    QSize frameSize() const;
    void paint(QPainter *painter) override;
signals:
    void stateChanged();
    void frameChanged();
    void pointerControlChanged();
    void touchControlChanged();
protected:
    void mousePressEvent(QMouseEvent *) override;
    void mouseMoveEvent(QMouseEvent *) override;
    void mouseReleaseEvent(QMouseEvent *) override;
    void mouseUngrabEvent() override;
    void touchEvent(QTouchEvent *) override;
    void touchUngrabEvent() override;
private:
    QRectF destinationRect(const QSize &) const;
    bool mapPointer(const QPointF &,QPoint &) const;
    bool sendPointerButton(bool,const QPoint &);
    void sendControl(const QJsonObject &);
    void clearPointer();
    void clearTouch();
    void cancelTouch();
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
    bool pointerAvailable_=false, pointerRequestPending_=false, pointerReleasePending_=false, pointerHeld_=false;
    qint64 pointerLease_=0;
    quint64 pointerButtons_=0;
    QSize pointerScope_;
    QPoint lastPointer_;
    QByteArray viewTokenDigest_, pointerTokenDigest_;
    bool touchAvailable_=false, touchPending_=false, touchReleasePending_=false, touchGranted_=false;
    int touchId_=-1;
    quint64 touchEvents_=0;
    mutable QMutex pixelsLock_;
    QImage pixels_;
};
