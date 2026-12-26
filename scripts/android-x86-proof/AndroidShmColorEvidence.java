import java.awt.image.BufferedImage;
import javax.imageio.ImageIO;
import java.nio.file.Path;

/** Color witness for actual captured SDK emulator frames, not a renderer.
 * Require large saturated regions from the genuine client and independent
 * foreground/native protocol receipts. No hardcoded sample coordinates. */
public final class AndroidShmColorEvidence {
    private static final class Region {
        long count,sx,sy;
        int minX=Integer.MAX_VALUE,minY=Integer.MAX_VALUE,maxX=-1,maxY=-1;
        void add(int x,int y) {
            count++; sx+=x; sy+=y;
            minX=Math.min(minX,x); minY=Math.min(minY,y);
            maxX=Math.max(maxX,x); maxY=Math.max(maxY,y);
        }
        double x(){return (double)sx/count;}
        double y(){return (double)sy/count;}
    }
    private static boolean white(int p) {
        return ((p>>16)&255)>=230 && ((p>>8)&255)>=230 && (p&255)>=230;
    }
    public static void main(String[] args)throws Exception {
        if(args.length!=2||!(args[0].equals("yellow")||args[0].equals("quadrants")||args[0].equals("magenta"))) System.exit(2);
        BufferedImage frame=ImageIO.read(Path.of(args[1]).toFile());
        if(frame==null||frame.getWidth()<200||frame.getHeight()<200) System.exit(2);
        int w=frame.getWidth(),h=frame.getHeight();
        long all=(long)w*h;
        Region yellow=new Region(),red=new Region(),green=new Region(),blue=new Region(),magenta=new Region();
        for(int y=0;y<h;y++) for(int x=0;x<w;x++) {
            int p=frame.getRGB(x,y),r=(p>>16)&255,g=(p>>8)&255,b=p&255;
            if(r>=230&&g>=230&&b<=25)yellow.add(x,y);
            if(r>=230&&g<=25&&b>=230)magenta.add(x,y);
            if(r>=230&&g<=25&&b<=25)red.add(x,y);
            if(g>=230&&r<=25&&b<=25)green.add(x,y);
            if(b>=230&&r<=25&&g<=25)blue.add(x,y);
        }
        if(args[0].equals("magenta")) {
            if(magenta.count<all/5 || magenta.maxX-magenta.minX<w/2 || magenta.maxY-magenta.minY<h/3)
                throw new AssertionError("No large actual causal magenta client region");
            System.out.printf("magenta pixels=%d fraction=%.4f bounds=%d,%d..%d,%d%n",
                magenta.count,(double)magenta.count/all,magenta.minX,magenta.minY,magenta.maxX,magenta.maxY);
            return;
        }
        if(args[0].equals("yellow")) {
            if(yellow.count<all/5 || yellow.maxX-yellow.minX<w/2 || yellow.maxY-yellow.minY<h/3) {
                throw new AssertionError("No large actual yellow client region");
            }
            System.out.printf("yellow pixels=%d fraction=%.4f bounds=%d,%d..%d,%d%n",
                yellow.count,(double)yellow.count/all,yellow.minX,yellow.minY,yellow.maxX,yellow.maxY);
            return;
        }
        if(red.count<all*3/100 || green.count<all*3/100 || blue.count<all*3/100 ||
            red.count+green.count+blue.count<all/5 ||
            green.x()-red.x()<w*.15 || blue.y()-red.y()<h*.15 ||
            Math.abs(red.y()-green.y())>h*.12 || Math.abs(red.x()-blue.x())>w*.12) {
            throw new AssertionError("Missing or misordered actual red/green/blue client quadrants");
        }
        // Infer the fourth quadrant's interior from the observed 3 client
        // region centers. This includes no predetermined screenshot pixel.
        double dx=green.x()-red.x(),dy=blue.y()-red.y();
        int x0=(int)(green.x()-dx*.30),x1=(int)(green.x()+dx*.30);
        int y0=(int)(blue.y()-dy*.30),y1=(int)(blue.y()+dy*.30);
        if(x0<0||y0<0||x1>=w||y1>=h||x0>=x1||y0>=y1)
            throw new AssertionError("Inferred fourth quadrant out of native bounds");
        long sample=0, whites=0;
        for(int y=y0;y<y1;y++)for(int x=x0;x<x1;x++){sample++;if(white(frame.getRGB(x,y)))whites++;}
        if(whites<sample*.90) throw new AssertionError("Actual fourth quadrant not white");
        System.out.printf("red=%d green=%d blue=%d centers=(%.1f,%.1f) (%.1f,%.1f) (%.1f,%.1f) white_fraction=%.4f%n",
            red.count,green.count,blue.count,red.x(),red.y(),green.x(),green.y(),blue.x(),blue.y(),(double)whites/sample);
    }
}
