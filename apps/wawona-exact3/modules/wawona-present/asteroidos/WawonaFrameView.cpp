#include "WawonaFrameView.hpp"
#include <QBuffer>
#include <QCryptographicHash>
#include <QtMath>
#include <QImageReader>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMutexLocker>
#include <QNetworkRequest>
#include <QNetworkProxy>
#include <QPainter>
#include <QRegularExpression>
#include <limits>

namespace {
constexpr quint64 MaxCompressedBytes=8*1024*1024;
constexpr int MaxDimension=2048;
constexpr qint64 MaxPixels=4*1024*1024;
const QRegularExpression SessionPattern(QStringLiteral("^[A-Za-z0-9._-]{1,64}$"));
bool validEndpoint(const QUrl &endpoint,const QString &session) {
    return endpoint.isValid() && endpoint.scheme()==QStringLiteral("ws")
        && (endpoint.host()==QStringLiteral("127.0.0.1") || endpoint.host()==QStringLiteral("::1"))
        && endpoint.port()>0 && endpoint.userInfo().isEmpty() && !endpoint.hasQuery()
        && !endpoint.hasFragment() && SessionPattern.match(session).hasMatch()
        && endpoint.path(QUrl::FullyEncoded)==QStringLiteral("/ws/")+session;
}
bool validToken(const QByteArray &token) {
    if(token.size()<16 || token.size()>256) return false;
    for(unsigned char c:token) if(c<0x21 || c>0x7e) return false;
    return true;
}
}

WawonaFrameView::WawonaFrameView(QQuickItem *parent):QQuickPaintedItem(parent) {
    setAntialiasing(false);
    setAcceptedMouseButtons(Qt::NoButton); // read-only; no synthesized Wayland input.
    // Consume touches only with their separately granted native capability.
    // Reject emulated mouse events even before that grant.
    setAcceptTouchEvents(true);
}
WawonaFrameView::~WawonaFrameView() { resetSocket(); }
void WawonaFrameView::setState(State state) {
    if(state_!=state){state_=state;emit stateChanged();}
}
bool WawonaFrameView::hasFrame() const {
    QMutexLocker lock(&pixelsLock_);return !pixels_.isNull();
}
QSize WawonaFrameView::frameSize() const {
    QMutexLocker lock(&pixelsLock_);return pixels_.size();
}
void WawonaFrameView::clearFrame() {
    {QMutexLocker lock(&pixelsLock_);pixels_=QImage();}
    frames_=0;update();emit frameChanged();
}
void WawonaFrameView::resetSocket() {
    ++epoch_; // queued callbacks from any former socket cannot mutate this view.
    if(socket_){
        socket_->disconnect(this);
        socket_->abort();
        socket_->deleteLater();
        socket_=nullptr;
    }
    session_.clear();
    pointerAvailable_=false;viewTokenDigest_.clear();pointerButtons_=0;touchEvents_=0;clearPointer();
}
void WawonaFrameView::closeSession() {
    resetSocket();clearFrame();setState(State::Disconnected);
}
void WawonaFrameView::fail() {
    resetSocket();clearFrame();setState(State::Failed);
}

bool WawonaFrameView::openReadOnly(const QUrl &endpoint,const QString &session,const QByteArray &token) {
    resetSocket();clearFrame();
    if(!validEndpoint(endpoint,session)||!validToken(token)){setState(State::Failed);return false;}
    session_=session;
    viewTokenDigest_=QCryptographicHash::hash(token,QCryptographicHash::Sha256);
    const quint64 epoch=epoch_;
    socket_=new QWebSocket(QString(),QWebSocketProtocol::VersionLatest,this);
    socket_->setProxy(QNetworkProxy::NoProxy);
    socket_->setMaxAllowedIncomingFrameSize(MaxCompressedBytes);
    socket_->setMaxAllowedIncomingMessageSize(MaxCompressedBytes);
    connect(socket_,&QWebSocket::connected,this,[this,epoch]{
        if(epoch==epoch_)setState(State::AwaitingWelcome);
    });
    connect(socket_,&QWebSocket::textMessageReceived,this,[this,epoch](const QString &message){receiveControl(message,epoch);});
    connect(socket_,&QWebSocket::binaryMessageReceived,this,[this,epoch](const QByteArray &bytes){receiveFrame(bytes,epoch);});
    connect(socket_,&QWebSocket::errorOccurred,this,[this,epoch](QAbstractSocket::SocketError){
        // Do not report URL, credential, remote error body or raw message.
        if(epoch==epoch_)fail();
    });
    connect(socket_,&QWebSocket::disconnected,this,[this,epoch]{
        if(epoch==epoch_){resetSocket();clearFrame();setState(State::Disconnected);}
    });
    QNetworkRequest request(endpoint);
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute,QNetworkRequest::ManualRedirectPolicy);
    request.setRawHeader("Authorization",QByteArray("Bearer ")+token);
    setState(State::Connecting);
    socket_->open(request);
    return true;
}

void WawonaFrameView::receiveControl(const QString &message,quint64 epoch) {
    if(epoch!=epoch_)return;
    if(message.size()>8192){fail();return;}
    QJsonParseError error;
    const auto doc=QJsonDocument::fromJson(message.toUtf8(),&error);
    const auto object=doc.object();
    if(error.error!=QJsonParseError::NoError || !doc.isObject()){fail();return;}
    const auto type=object.value("type").toString();
    if(state_==State::AwaitingWelcome){
        if(type!="welcome" || object.value("session").toString()!=session_){fail();return;}
        pointerAvailable_=object.value("pointer_available").toBool(false);
        setState(State::AwaitingFrame);return;
    }
    if(state_!=State::Live){fail();return;}
    if(type=="pointer_granted" && pointerRequestPending_){
        const auto lease=object.value("lease").toInteger(-1);
        if(lease<=0||object.value("width").toInt(-1)!=pointerScope_.width()
            ||object.value("height").toInt(-1)!=pointerScope_.height()
            ||pointerScope_!=frameSize()){fail();return;}
        pointerRequestPending_=false;pointerLease_=lease;touchAvailable_=object.value("touch_available").toBool(false);
        setAcceptedMouseButtons(Qt::LeftButton);
        emit pointerControlChanged();return;
    }
    if(type=="pointer_denied" && (pointerRequestPending_||pointerLease_>0||pointerReleasePending_)){
        clearPointer();return;
    }
    if(type=="pointer_released" && pointerReleasePending_){
        clearPointer();return;
    }
    if(type=="touch_granted" && touchPending_ && pointerLease_>0 && object.value("lease").toInteger(-1)==pointerLease_){
        touchPending_=false;touchGranted_=true;emit touchControlChanged();return;
    }
    if(type=="touch_denied" && (touchPending_||touchGranted_||touchReleasePending_)){
        clearTouch();return;
    }
    if(type=="touch_released" && touchReleasePending_){clearTouch();return;}
    fail();
}

void WawonaFrameView::receiveFrame(const QByteArray &bytes,quint64 epoch) {
    if(epoch!=epoch_)return;
    if((state_!=State::AwaitingFrame && state_!=State::Live)
        || bytes.size()<8 || quint64(bytes.size())>MaxCompressedBytes
        || !bytes.startsWith(QByteArray::fromHex("89504e470d0a1a0a"))){fail();return;}
    QBuffer buffer;buffer.setData(bytes);buffer.open(QIODevice::ReadOnly);
    QImageReader reader(&buffer,"PNG");
    reader.setAutoTransform(false);
    const auto size=reader.size();
    if(size.width()<=0||size.height()<=0||size.width()>MaxDimension||size.height()>MaxDimension
        ||qint64(size.width())*size.height()>MaxPixels){fail();return;}
    auto frame=reader.read();
    if(frame.isNull()||frame.size()!=size||frames_==std::numeric_limits<quint64>::max()){fail();return;}
    // The authenticated bridge sends ordered PNG messages; it rejects stale
    // producer generations and non-monotonic sequence numbers server-side.
    // This wire version does not expose a producer sequence to the viewer.
    if(pointerScope_.isValid() && pointerScope_!=size)releasePointerControl();
    {QMutexLocker lock(&pixelsLock_);pixels_=std::move(frame);}
    ++frames_;setState(State::Live);update();emit frameChanged();
}
void WawonaFrameView::paint(QPainter *painter) {
    QImage image;
    {QMutexLocker lock(&pixelsLock_);image=pixels_;}
    painter->fillRect(boundingRect(),Qt::black);
    if(image.isNull())return;
    const QRectF target=destinationRect(image.size());
    painter->setRenderHint(QPainter::SmoothPixmapTransform,false);
    painter->drawImage(target,image);
}

void WawonaFrameView::sendControl(const QJsonObject &body){
    if(socket_&&socket_->state()==QAbstractSocket::ConnectedState)
        socket_->sendTextMessage(QString::fromUtf8(QJsonDocument(body).toJson(QJsonDocument::Compact)));
}
void WawonaFrameView::clearPointer(){
    const bool changed=pointerLease_>0||pointerRequestPending_||pointerReleasePending_;
    pointerLease_=0;pointerRequestPending_=false;pointerReleasePending_=false;
    touchAvailable_=false;pointerTokenDigest_.clear();clearTouch();
    pointerHeld_=false;pointerScope_=QSize();setAcceptedMouseButtons(Qt::NoButton);
    if(changed)emit pointerControlChanged();
}
bool WawonaFrameView::requestPointerControl(const QByteArray &seatToken){
    if(state_!=State::Live||!pointerAvailable_||!socket_||pointerLease_>0||pointerRequestPending_
        ||pointerReleasePending_||!validToken(seatToken)
        ||QCryptographicHash::hash(seatToken,QCryptographicHash::Sha256)==viewTokenDigest_)return false;
    const QSize scope=frameSize();
    if(!scope.isValid())return false;
    pointerScope_=scope;pointerRequestPending_=true;
    pointerTokenDigest_=QCryptographicHash::hash(seatToken,QCryptographicHash::Sha256);
    sendControl({{"type","claim_pointer"},{"token",QString::fromLatin1(seatToken)},
        {"width",scope.width()},{"height",scope.height()}});
    return true;
}
void WawonaFrameView::releasePointerControl(){
    if(pointerLease_<=0 && !pointerRequestPending_)return;
    // The bridge tears down held buttons with the native lease. Disable local
    // event delivery immediately; do not wait for the acknowledgement.
    pointerLease_=0;pointerHeld_=false;pointerRequestPending_=false;
    touchAvailable_=false;clearTouch();
    pointerReleasePending_=true;pointerScope_=QSize();setAcceptedMouseButtons(Qt::NoButton);
    sendControl({{"type","release_pointer"}});
    emit pointerControlChanged();
}
QRectF WawonaFrameView::destinationRect(const QSize &source) const{
    QSizeF fit(source);fit.scale(boundingRect().size(),Qt::KeepAspectRatio);
    return QRectF((width()-fit.width())/2,(height()-fit.height())/2,fit.width(),fit.height());
}
bool WawonaFrameView::mapPointer(const QPointF &position,QPoint &mapped) const{
    if(pointerLease_<=0||pointerScope_!=frameSize()||!pointerScope_.isValid()
        ||width()<=0||height()<=0||!qIsFinite(position.x())||!qIsFinite(position.y()))return false;
    const auto fit=destinationRect(pointerScope_);
    if(fit.width()<=0||fit.height()<=0)return false;
    const qreal x=(position.x()-fit.x())/fit.width();
    const qreal y=(position.y()-fit.y())/fit.height();
    if(x<0||x>=1||y<0||y>=1)return false; // letterbox is never client input
    mapped=QPoint(qFloor(x*pointerScope_.width()),qFloor(y*pointerScope_.height()));
    return mapped.x()>=0&&mapped.y()>=0&&mapped.x()<pointerScope_.width()&&mapped.y()<pointerScope_.height();
}
bool WawonaFrameView::sendPointerButton(bool pressed,const QPoint &point){
    if(pointerLease_<=0||state_!=State::Live||!socket_||socket_->state()!=QAbstractSocket::ConnectedState)return false;
    sendControl({{"type","pointer_button"},{"lease",pointerLease_},{"x",point.x()},{"y",point.y()},{"pressed",pressed}});
    ++pointerButtons_;return true;
}
void WawonaFrameView::mousePressEvent(QMouseEvent *event){
    QPoint point;
    if(event->source()!=Qt::MouseEventNotSynthesized||event->button()!=Qt::LeftButton||pointerHeld_||!mapPointer(event->position(),point)
        ||!sendPointerButton(true,point)){event->ignore();return;}
    lastPointer_=point;pointerHeld_=true;event->accept();
}
void WawonaFrameView::mouseMoveEvent(QMouseEvent *event){
    if(event->source()!=Qt::MouseEventNotSynthesized||!pointerHeld_){event->ignore();return;}
    QPoint point;
    if(!mapPointer(event->position(),point)){releasePointerControl();event->accept();return;}
    lastPointer_=point;
    sendControl({{"type","move_pointer"},{"lease",pointerLease_},{"x",point.x()},{"y",point.y()}});
    event->accept();
}
void WawonaFrameView::mouseReleaseEvent(QMouseEvent *event){
    if(event->source()!=Qt::MouseEventNotSynthesized||!pointerHeld_||event->button()!=Qt::LeftButton){event->ignore();return;}
    QPoint point;
    if(!mapPointer(event->position(),point))point=lastPointer_;
    pointerHeld_=false;
    if(!sendPointerButton(false,point))releasePointerControl();
    event->accept();
}
void WawonaFrameView::mouseUngrabEvent(){
    if(pointerHeld_)releasePointerControl();
    QQuickPaintedItem::mouseUngrabEvent();
}

void WawonaFrameView::clearTouch(){
    const bool changed=touchGranted_||touchPending_||touchReleasePending_;
    touchGranted_=false;touchPending_=false;touchReleasePending_=false;touchId_=-1;
    if(changed)emit touchControlChanged();
}
bool WawonaFrameView::requestTouchControl(const QByteArray &touchToken){
    const auto digest=QCryptographicHash::hash(touchToken,QCryptographicHash::Sha256);
    if(state_!=State::Live||pointerLease_<=0||!touchAvailable_||touchGranted_||touchPending_
        ||touchReleasePending_||!validToken(touchToken)||digest==viewTokenDigest_||digest==pointerTokenDigest_)return false;
    touchPending_=true;
    sendControl({{"type","claim_touch"},{"lease",pointerLease_},{"token",QString::fromLatin1(touchToken)}});
    return true;
}
void WawonaFrameView::cancelTouch(){
    if(touchId_<0)return;
    touchId_=-1;
    if(touchGranted_&&pointerLease_>0){
        sendControl({{"type","touch_cancel"},{"lease",pointerLease_}});++touchEvents_;
    }
}
void WawonaFrameView::releaseTouchControl(){
    if(pointerLease_<=0||(!touchGranted_&&!touchPending_))return;
    touchGranted_=false;touchPending_=false;touchId_=-1;touchReleasePending_=true;
    sendControl({{"type","release_touch"},{"lease",pointerLease_}});
    emit touchControlChanged();
}
void WawonaFrameView::touchEvent(QTouchEvent *event){
    if(!touchGranted_||pointerLease_<=0){event->ignore();return;}
    if(event->type()==QEvent::TouchCancel){cancelTouch();event->accept();return;}
    const auto points=event->points();
    if(points.size()!=1){
        cancelTouch();event->accept();return; // single-contact only
    }
    const auto &contact=points.first();
    QPoint mapped;
    if(contact.state()==QEventPoint::State::Pressed){
        if(touchId_>=0||!mapPointer(contact.position(),mapped)){event->ignore();return;}
        touchId_=contact.id();
        sendControl({{"type","touch_down"},{"lease",pointerLease_},{"x",mapped.x()},{"y",mapped.y()}});
        ++touchEvents_;event->accept();return;
    }
    if(touchId_<0||contact.id()!=touchId_){event->ignore();return;}
    if(contact.state()==QEventPoint::State::Released){
        touchId_=-1;sendControl({{"type","touch_up"},{"lease",pointerLease_}});
        ++touchEvents_;event->accept();return;
    }
    if(contact.state()==QEventPoint::State::Updated){
        if(!mapPointer(contact.position(),mapped)){cancelTouch();event->accept();return;}
        sendControl({{"type","touch_move"},{"lease",pointerLease_},{"x",mapped.x()},{"y",mapped.y()}});
        ++touchEvents_;
    }
    event->accept();
}
void WawonaFrameView::touchUngrabEvent(){
    cancelTouch();
    QQuickPaintedItem::touchUngrabEvent();
}
