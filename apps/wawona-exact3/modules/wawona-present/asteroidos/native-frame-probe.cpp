// Independent native Qt display proof of the app-owned Wawona frame provider.
// The harness observes real rendered pixels; it never writes a frame.
#include "WawonaFrameView.hpp"
#include <QGuiApplication>
#include <QQuickWindow>
#include <QTimer>
#include <QDebug>
#include <QDir>
#include <array>

int main(int argc,char **argv){
    QGuiApplication app(argc,argv);
    const auto args=app.arguments();
    if(args.size()!=4)return 2;
    const QUrl endpoint(args[1],QUrl::StrictMode);
    const QString session=args[2];
    const QString out=args[3];
    QByteArray token=qgetenv("WAWONA_NATIVE_FRAME_TOKEN");
    qunsetenv("WAWONA_NATIVE_FRAME_TOKEN");
    if(token.isEmpty()||!QDir().mkpath(out))return 2;
    QQuickWindow window;
    window.setColor(Qt::black);window.setGeometry(0,0,240,240);
    auto *view=new WawonaFrameView(window.contentItem());
    view->setWidth(240);view->setHeight(240);
    window.show();
    // Fail locally before network use if asked to connect outside the scope.
    if(view->openReadOnly(QUrl(QStringLiteral("ws://example.invalid/ws/")+session),session,token)
        || view->openReadOnly(endpoint,session+"-other",token)
        || view->hasFrame())return 3;
    if(!view->openReadOnly(endpoint,session,QByteArray("incorrect-test-token-not-valid")))return 4;
    enum Phase { WrongToken, WaitAuth, Yellow, Quadrants, Revocation, Done };
    Phase phase=WrongToken;
    const std::array<QColor,4> yellow={Qt::yellow,Qt::yellow,Qt::yellow,Qt::yellow};
    const std::array<QColor,4> quadrants={Qt::red,Qt::green,Qt::blue,Qt::white};
    const std::array<QColor,4> black={Qt::black,Qt::black,Qt::black,Qt::black};
    auto sampled=[](const QImage &image) {
        return std::array<QColor,4>{image.pixelColor(60,80),image.pixelColor(180,80),
            image.pixelColor(60,160),image.pixelColor(180,160)};
    };
    QTimer poll;
    poll.setInterval(35);
    QObject::connect(&poll,&QTimer::timeout,&app,[&]{
        const auto state=view->state();
        if(phase==WrongToken && state==WawonaFrameView::State::Failed){
            if(view->hasFrame()){app.exit(5);return;}
            qInfo()<<"wrong token refused with no frame";
            phase=WaitAuth;
            if(!view->openReadOnly(endpoint,session,token)){app.exit(6);return;}
            token.fill('\0');token.clear();
        }else if(phase==WaitAuth && state==WawonaFrameView::State::AwaitingFrame){
            if(view->hasFrame()){app.exit(7);return;}
            qInfo()<<"authorized awaiting actual client frame";
            phase=Yellow;
        }else if((phase==Yellow||phase==Quadrants)&&view->hasFrame()){
            if(view->frameSize()!=QSize(96,64)){app.exit(8);return;}
            const auto image=window.grabWindow();
            if(image.size()!=QSize(240,240)){app.exit(9);return;}
            if(image.pixelColor(120,5)!=Qt::black || image.pixelColor(120,235)!=Qt::black)return;
            if(phase==Yellow && sampled(image)==yellow){
                if(!image.save(out+"/first.png")){app.exit(10);return;}
                qInfo()<<"actual first native client frame correct";
                phase=Quadrants;
            }else if(phase==Quadrants && sampled(image)==quadrants){
                if(view->deliveredFrames()<2 || !image.save(out+"/quadrants.png")){app.exit(11);return;}
                qInfo()<<"actual second native client frame correct";
                phase=Revocation;
            }
        }else if(phase==Revocation && !view->hasFrame() &&
                 (state==WawonaFrameView::State::Disconnected||state==WawonaFrameView::State::Failed)){
            const auto image=window.grabWindow();
            if(image.size()!=QSize(240,240)||sampled(image)!=black)return;
            if(!image.save(out+"/revoked.png")){app.exit(12);return;}
            qInfo()<<"actual producer revocation cleared native frame";
            phase=Done;app.exit(0);
        }
    });
    poll.start();
    QTimer::singleShot(45000,&app,[&]{qCritical()<<"native display verification timeout phase"<<phase;app.exit(13);});
    return app.exec();
}
