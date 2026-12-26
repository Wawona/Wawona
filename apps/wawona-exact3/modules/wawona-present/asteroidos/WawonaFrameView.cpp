#include "WawonaFrameView.hpp"
#include <QBuffer>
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
    if(state_!=State::AwaitingWelcome || message.size()>8192){fail();return;}
    QJsonParseError error;
    const auto doc=QJsonDocument::fromJson(message.toUtf8(),&error);
    const auto object=doc.object();
    if(error.error!=QJsonParseError::NoError || !doc.isObject()
        || object.value("type").toString()!=QStringLiteral("welcome")
        || object.value("session").toString()!=session_){fail();return;}
    // The host authenticates the socket and owns the producer generation.
    // No input messages or seat grants are requested by this provider.
    setState(State::AwaitingFrame);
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
    {QMutexLocker lock(&pixelsLock_);pixels_=std::move(frame);}
    ++frames_;setState(State::Live);update();emit frameChanged();
}
void WawonaFrameView::paint(QPainter *painter) {
    QImage image;
    {QMutexLocker lock(&pixelsLock_);image=pixels_;}
    painter->fillRect(boundingRect(),Qt::black);
    if(image.isNull())return;
    QSizeF size(image.size());size.scale(boundingRect().size(),Qt::KeepAspectRatio);
    const QRectF target((width()-size.width())/2,(height()-size.height())/2,size.width(),size.height());
    painter->setRenderHint(QPainter::SmoothPixmapTransform,false);
    painter->drawImage(target,image);
}
