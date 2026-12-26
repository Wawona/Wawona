#include "WawonaFrameView.hpp"
#include <QFile>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickWindow>
#include <QTimer>
#include <QVariantMap>
#include <functional>
#include <memory>

// Test-only native credential injection. The Rust driver and QML receive
// neither endpoint credentials nor token; a production host must supply its
// own verified session broker. Never infer authorization from Contract props.
namespace {
struct Credential { QUrl endpoint; QString session; QByteArray token; QString output; };
std::unique_ptr<Credential> credential;
int checkAndSave(QQuickItem *item,const QString &name,int stage){
    auto *window=item->window();
    if(!window||!credential)return 1;
    const QImage image=window->grabWindow().convertToFormat(QImage::Format_RGB32);
    const QRectF rect=item->mapRectToScene(QRectF(0,0,item->width(),item->height()));
    if(image.isNull()||rect.width()<40||rect.height()<40)return 2;
    QSizeF fit(96,64);fit.scale(rect.size(),Qt::KeepAspectRatio);
    const QRectF content(rect.center()-QPointF(fit.width()/2,fit.height()/2),fit);
    const QColor expected[3][4]={{Qt::yellow,Qt::yellow,Qt::yellow,Qt::yellow},
        {Qt::red,Qt::green,Qt::blue,Qt::white},{Qt::black,Qt::black,Qt::black,Qt::black}};
    for(int i=0;i<4;++i){
        const QPoint point(qRound(content.x()+content.width()*(i%2?0.75:0.25)),
            qRound(content.y()+content.height()*(i/2?0.75:0.25)));
        if(!image.rect().contains(point)||image.pixelColor(point)!=expected[stage][i])return 3;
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
                if(number==1||number==2)capture(number==1?0:1);
            }else if(presented_==2)capture(2);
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
        frame_.closeSession();opened_=false;session_=next;presented_=0;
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
            const QString name=step==0?"product-first":step==1?"product-quadrants":"product-revoked";
            const int result=checkAndSave(&frame_,name,step);
            if(result){qCritical()<<"actual native product frame verification failed"<<step<<result;QCoreApplication::exit(35);return;}
            ++presented_;
            if(step==0)qInfo()<<"actual first product native client frame correct";
            if(step==1)qInfo()<<"actual second product native client frame correct";
            if(step==2)qInfo()<<"actual product native producer revocation cleared frame";
        });
    }
    WawonaFrameView frame_;
    QVariantMap row_;
    QString token_,session_;
    bool opened_=false;
    int presented_=0;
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
    if(record.size()!=4)return 36;
    credential=std::make_unique<Credential>(Credential{
        QUrl(record.value("endpoint").toString()),record.value("session").toString(),
        record.value("token").toString().toLatin1(),record.value("output").toString()});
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
