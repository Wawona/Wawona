#include "WawonaFrameView.hpp"
#include <QAccessible>
#include <QFile>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickWindow>
#include <QTest>
#include <QTimer>
#include <QVariantMap>
#include <functional>
#include <memory>

// Test-only native credential injection. The Rust driver and QML receive
// neither endpoint credentials nor token; a production host must supply its
// own verified session broker. Never infer authorization from Contract props.
namespace {
struct Credential { QUrl endpoint; QString session; QByteArray token; QString output; QByteArray seatToken; QByteArray touchToken; bool cancelTest=false; };
std::unique_ptr<Credential> credential;
int expectedFrames(){return credential->seatToken.isEmpty()?2:credential->touchToken.isEmpty()?3:credential->cancelTest?5:4;}
QPointingDevice *testTouchDevice(){static auto *device=QTest::createTouchDevice(QInputDevice::DeviceType::TouchScreen);return device;}
QQuickItem *activeTitle(QQuickItem *item){
    if(!item||!item->isVisible())return nullptr;
    if(item->objectName().startsWith("native-text-") &&
        item->property("text").toString()==QStringLiteral("Apple Container"))return item;
    for(auto *child:item->childItems())if(auto *title=activeTitle(child))return title;
    return nullptr;
}
bool verifyActiveTitle(QQuickWindow *window){
    auto *title=activeTitle(window->contentItem());
    if(!title){qCritical()<<"missing native active session title";return false;}
    const QString name=title->property("text").toString();
    const auto rect=title->mapRectToScene(QRectF(0,0,title->width(),title->height()));
    const int elide=title->property("elide").toInt();
    // QQuickText exposes the resolved native truncation state. The accessible
    // interface must retain the original complete name, never the painted
    // truncated text. Qt::ElideRight is the stock platform behavior.
    auto *a11y=QAccessible::queryAccessibleInterface(title);
    const QString accessible=a11y?a11y->text(QAccessible::Name):QString{};
    const double contentWidth=title->property("contentWidth").toDouble();
    const bool truncated=title->property("truncated").toBool();
    const bool clipped=title->clip();
    qInfo().noquote()<<"native active title receipt"<<QString::fromUtf8(QJsonDocument(QJsonObject{
        {"title",name},{"accessible",accessible},{"elide",elide},{"truncated",truncated},
        {"clip",clipped},{"content_width",contentWidth},{"rect",QJsonArray{rect.x(),rect.y(),rect.width(),rect.height()}}
    }).toJson(QJsonDocument::Compact));
    return a11y && a11y->role()==QAccessible::StaticText && accessible==name &&
        elide==Qt::ElideRight && clipped && rect.width()>0 && rect.height()>0 &&
        (truncated || contentWidth<=rect.width()+0.5);
}
int checkAndSave(QQuickItem *item,const QString &name,int stage){
    auto *window=item->window();
    if(!window||!credential)return 1;
    const QImage image=window->grabWindow().convertToFormat(QImage::Format_RGB32);
    const QRectF rect=item->mapRectToScene(QRectF(0,0,item->width(),item->height()));
    if(image.isNull()||rect.width()<40||rect.height()<40)return 2;
    if(stage==0 && !verifyActiveTitle(window))return 6;
    QSizeF fit(96,64);fit.scale(rect.size(),Qt::KeepAspectRatio);
    const QRectF content(rect.center()-QPointF(fit.width()/2,fit.height()/2),fit);
    const QColor orange(255,128,0);
    const QColor blue(0,128,255);
    const QColor expected[6][4]={{Qt::yellow,Qt::yellow,Qt::yellow,Qt::yellow},
        {Qt::red,Qt::green,Qt::blue,Qt::white},{Qt::magenta,Qt::magenta,Qt::magenta,Qt::magenta},
        {orange,orange,orange,orange},{blue,blue,blue,blue},{Qt::black,Qt::black,Qt::black,Qt::black}};
    const int palette=stage==expectedFrames()?5:stage;
    for(int i=0;i<4;++i){
        const QPoint point(qRound(content.x()+content.width()*(i%2?0.75:0.25)),
            qRound(content.y()+content.height()*(i/2?0.75:0.25)));
        if(!image.rect().contains(point)||image.pixelColor(point)!=expected[palette][i])return 3;
    }
    const double vertical=(rect.height()-content.height())/2;
    const double horizontal=(rect.width()-content.width())/2;
    if(qMax(vertical,horizontal)>=2){
        const QPoint letter=qMax(vertical,horizontal)==vertical
            ?QPoint(qRound(rect.center().x()),qRound(rect.top()+vertical/2))
            :QPoint(qRound(rect.left()+horizontal/2),qRound(rect.center().y()));
        if(!image.rect().contains(letter)||image.pixelColor(letter)!=Qt::black)return 5;
    }
    if(!image.save(credential->output+"/"+name+".png"))return 4;
    qInfo()<<"actual native product frame viewport"<<rect<<"capture"<<name;
    return 0;
}
}
class WawonaFrameMount : public QQuickItem {
    Q_OBJECT
    Q_PROPERTY(QVariantMap rowData READ rowData WRITE setRowData NOTIFY rowDataChanged)
    Q_PROPERTY(QString presentationToken READ presentationToken WRITE setPresentationToken)
public:
    explicit WawonaFrameMount(QQuickItem *parent=nullptr):QQuickItem(parent),frame_(this){
        QObject::connect(&frame_,&WawonaFrameView::stateChanged,this,[this]{
            if(frame_.state()==WawonaFrameView::State::AwaitingFrame)qInfo()<<"actual product native viewer authorized";
        });
        QObject::connect(&frame_,&WawonaFrameView::frameChanged,this,[this]{
            if(frame_.hasFrame()){
                const auto number=frame_.deliveredFrames();
                if(number<=quint64(expectedFrames()))capture(int(number-1));
            }else if(presented_==expectedFrames())capture(presented_);
        });
        QObject::connect(&frame_,&WawonaFrameView::pointerControlChanged,this,[this]{
            if(pointerPhase_==1){
                if(frame_.pointerGranted()){QCoreApplication::exit(37);return;}
                qInfo()<<"actual native wrong seat token refused";
                pointerPhase_=2;
                if(!frame_.requestPointerControl(credential->seatToken))QCoreApplication::exit(37);
            }else if(pointerPhase_==2){
                if(!frame_.pointerGranted()){QCoreApplication::exit(37);return;}
                pointerPhase_=3;
                qInfo()<<"actual native separate pointer lease granted";
                QTimer::singleShot(40,this,[this]{exercisePointer();});
            }
        });
        QObject::connect(&frame_,&WawonaFrameView::touchControlChanged,this,[this]{
            if(touchPhase_==1){
                if(frame_.touchGranted()){QCoreApplication::exit(38);return;}
                qInfo()<<"actual native wrong touch token refused";
                touchPhase_=2;
                if(!frame_.requestTouchControl(credential->touchToken))QCoreApplication::exit(38);
            }else if(touchPhase_==2){
                if(!frame_.touchGranted()){QCoreApplication::exit(38);return;}
                touchPhase_=3;
                qInfo()<<"actual native separate touch granted";
                QTimer::singleShot(40,this,[this]{exerciseTouch(true);});
            }
        });
    }
    ~WawonaFrameMount() override{
        if(opened_)qInfo()<<"actual Wawona product native provider retired";
        frame_.closeSession();
    }
    QVariantMap rowData() const{return row_;}
    QString presentationToken() const{return token_;}
    void setPresentationToken(const QString &value){token_=value;}
    void setRowData(const QVariantMap &value){
        if(row_==value)return;
        const QString next=value.value("props").toMap().value("machineId").toString();
        row_=value;emit rowDataChanged();
        if(next==session_)return;
        frame_.closeSession();opened_=false;session_=next;presented_=0;pointerPhase_=0;touchPhase_=0;
        if(!credential||session_!=credential->session)return;
        opened_=frame_.openReadOnly(credential->endpoint,credential->session,credential->token);
        if(opened_)qInfo()<<"actual Wawona product native provider mounted";
    }
signals:
    void rowDataChanged();
    void viewRequested(QString token,double node,double generation,QString event,QVariantList args);
protected:
    void geometryChange(const QRectF &now,const QRectF &before) override{
        QQuickItem::geometryChange(now,before);frame_.setSize(now.size());
    }
private:
    void capture(int step){
        // Qt repaint is asynchronous; capture the actual window after update.
        QTimer::singleShot(70,this,[this,step]{
            if(step!=presented_)return;
            const bool pointerMode=!credential->seatToken.isEmpty();
            const bool touchMode=!credential->touchToken.isEmpty();
            const QString name=step==0?"product-first":step==1?"product-quadrants":step==2&&pointerMode?"product-pointer":step==3&&touchMode?"product-touch":step==4&&credential->cancelTest?"product-touch-cancel":"product-revoked";
            const int result=checkAndSave(&frame_,name,step);
            if(result){qCritical()<<"actual native product frame verification failed"<<step<<result;QCoreApplication::exit(35);return;}
            ++presented_;
            if(step==0)qInfo()<<"actual first product native client frame correct";
            if(step==1){
                qInfo()<<"actual second product native client frame correct";
                if(pointerMode){
                    // Explicitly provisioned isolated lab controller. This is
                    // not production consent or an implicit viewer grant.
                    if(frame_.requestPointerControl(credential->token)){QCoreApplication::exit(37);return;}
                    pointerPhase_=1;
                    if(!frame_.requestPointerControl(QByteArray(48,'x')))QCoreApplication::exit(37);
                }
            }
            if(step==2&&pointerMode){
                qInfo()<<"actual native pointer client magenta frame";
                if(touchMode){
                    exerciseTouch(false);
                    if(frame_.requestTouchControl(credential->seatToken)){QCoreApplication::exit(38);return;}
                    touchPhase_=1;
                    if(!frame_.requestTouchControl(QByteArray(48,'y')))QCoreApplication::exit(38);
                }
            }
            if(step==3&&touchMode){
                qInfo()<<"actual native touch client orange frame";
                if(credential->cancelTest)QTimer::singleShot(40,this,[this]{exerciseCancel();});
            }
            if(step==4&&credential->cancelTest)qInfo()<<"actual native cancelled held touch client blue frame";
            if(step==expectedFrames()){
                if(frame_.pointerGranted()||frame_.touchGranted()){QCoreApplication::exit(37);return;}
                qInfo()<<"actual product native producer revocation cleared frame";
            }
        });
    }
    void exercisePointer(){
        auto *window=frame_.window();
        if(!window||!frame_.pointerGranted()){QCoreApplication::exit(37);return;}
        const QSizeF target(frame_.frameSize());QSizeF fit=target;
        fit.scale(QSizeF(frame_.width(),frame_.height()),Qt::KeepAspectRatio);
        const double vertical=(frame_.height()-fit.height())/2;
        const double horizontal=(frame_.width()-fit.width())/2;
        if(qMax(vertical,horizontal)>=2){
            const QPointF local=vertical>=horizontal?QPointF(frame_.width()/2,vertical/2):QPointF(horizontal/2,frame_.height()/2);
            const QPoint blocked=frame_.mapToScene(local).toPoint();
            QTest::mouseClick(window,Qt::LeftButton,Qt::NoModifier,blocked,20);
            if(frame_.pointerButtonsSent()!=0){QCoreApplication::exit(37);return;}
            qInfo()<<"native black letterbox click refused";
        }else{
            // A source-aspect-matching viewport has no sufficiently wide
            // integer-pixel letterbox target for this diagnostic.
            qInfo()<<"native letterbox negative test not applicable: less than two logical pixels"<<horizontal<<vertical;
        }
        const QPoint active=frame_.mapToScene(QPointF(frame_.width()/2,frame_.height()/2)).toPoint();
        QTest::mouseClick(window,Qt::LeftButton,Qt::NoModifier,active,20);
        if(frame_.pointerButtonsSent()!=2){QCoreApplication::exit(37);return;}
        qInfo()<<"actual native QTest pointer press/release sent";
    }
    void exerciseTouch(bool granted){
        auto *window=frame_.window();
        if(!window||frame_.touchGranted()!=granted){QCoreApplication::exit(38);return;}
        auto *device=testTouchDevice();
        // The independently provisioned client expects center (48,32) on
        // 96x64. Real Qt touches are sent to the actual mounted window, not
        // to the provider's protocol functions.
        const QPoint center=frame_.mapToScene(QPointF(frame_.width()/2,frame_.height()/2)).toPoint();
        QTest::touchEvent(window,device).press(0,center,window);
        QTest::touchEvent(window,device).release(0,center,window);
        if(frame_.touchEventsSent()!=(granted?2:0)||frame_.pointerButtonsSent()!=2){
            qCritical()<<"native touch dispatch count mismatch"<<granted<<frame_.touchEventsSent()<<frame_.pointerButtonsSent();
            QCoreApplication::exit(38);return;
        }
        if(granted)qInfo()<<"actual native QTest single touch down/up sent without mouse emulation";
        else qInfo()<<"native touch before grant refused without mouse emulation";
    }
    void exerciseCancel(){
        auto *window=frame_.window();
        if(!window||!frame_.touchGranted()||frame_.touchEventsSent()!=2){QCoreApplication::exit(39);return;}
        auto *device=testTouchDevice();
        const QPoint center=frame_.mapToScene(QPointF(frame_.width()/2,frame_.height()/2)).toPoint();
        QTest::touchEvent(window,device).press(0,center,window);
        if(frame_.touchEventsSent()!=3||frame_.pointerButtonsSent()!=2){QCoreApplication::exit(39);return;}
        qInfo()<<"actual native QTest contact held before cancellation";
        // Qt 6.10 QTest has no cancel sequence API. Deliver its documented
        // native QTouchEvent to the actual QQuickWindow; the delivery agent
        // must find the held grabber and route cancellation, not call the
        // provider's cancelTouch() or write WebSocket messages directly.
        QTimer::singleShot(100,this,[this,window,device,center]{
            QTouchEvent cancel(QEvent::TouchCancel,device);
            QCoreApplication::sendEvent(window,&cancel);
            if(frame_.touchEventsSent()!=4||frame_.pointerButtonsSent()!=2){
                qCritical()<<"native Qt held cancel dispatch mismatch"<<frame_.touchEventsSent()<<frame_.pointerButtonsSent();
                QCoreApplication::exit(39);return;
            }
            qInfo()<<"actual Qt window TouchCancel routed to held native view without mouse emulation";
            // A stale platform release after cancellation must not emit an up
            // or a synthesized mouse button; also release QTest device state.
            QTest::touchEvent(window,device).release(0,center,window);
            if(frame_.touchEventsSent()!=4||frame_.pointerButtonsSent()!=2){QCoreApplication::exit(39);return;}
            qInfo()<<"native stale release after cancellation suppressed";
        });
    }
    WawonaFrameView frame_;
    QVariantMap row_;
    QString token_,session_;
    bool opened_=false;
    int presented_=0,pointerPhase_=0,touchPhase_=0;
};
int runExactNativePair(int,char **,const std::function<QVariantMap(QQmlEngine*)>&);
int main(int argc,char **argv){
    bool okay=false;
    int fd=qEnvironmentVariableIntValue("WWN_NATIVE_CREDENTIAL_FD",&okay);
    qunsetenv("WWN_NATIVE_CREDENTIAL_FD");
    QFile pipe;
    if(!okay||fd<3||!pipe.open(fd,QIODevice::ReadOnly,QFileDevice::AutoCloseHandle))return 36;
    const QByteArray input=pipe.read(4097);
    pipe.close();
    if(input.size()>4096)return 36;
    auto record=QJsonDocument::fromJson(input).object();
    if(record.size()<4||record.size()>7)return 36;
    credential=std::make_unique<Credential>(Credential{
        QUrl(record.value("endpoint").toString()),record.value("session").toString(),
        record.value("token").toString().toLatin1(),record.value("output").toString(),record.value("seat_token").toString().toLatin1(),record.value("touch_token").toString().toLatin1(),record.value("cancel_test").toBool(false)});
    if(credential->token.isEmpty()||credential->output.isEmpty())return 36;
    return runExactNativePair(argc,argv,[](QQmlEngine *engine){
        qmlRegisterType<WawonaFrameMount>("Wawona.NativeFrame",1,0,"FrameMount");
        auto *component=new QQmlComponent(engine,engine);
        component->setData("import QtQuick\nimport Wawona.NativeFrame 1.0\nFrameMount {}",QUrl());
        if(component->isError()){qCritical()<<"app native frame factory refused";return QVariantMap{};}
        return QVariantMap{{"local/wawona-present:local-s14-wawona-present-wayland-present",QVariant::fromValue(static_cast<QObject*>(component))}};
    });
}
#include "native-product-mount.moc"
