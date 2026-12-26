import java.nio.file.Path;
import java.util.*;
import java.util.regex.Pattern;
import javax.xml.parsers.DocumentBuilderFactory;
import org.w3c.dom.*;

/** Inspect real UIAutomator XML, never derive an input from guessed pixels. */
public final class AndroidUiEvidence {
    private static final Pattern BOX = Pattern.compile("\\[(-?\\d+),(-?\\d+)]\\[(-?\\d+),(-?\\d+)]");
    private record Rect(int x1,int y1,int x2,int y2) {
        boolean positive() { return x2>x1 && y2>y1; }
        int x() { return (x1+x2)/2; }
        int y() { return (y1+y2)/2; }
        boolean contains(int x,int y) { return x>=x1 && x<x2 && y>=y1 && y<y2; }
    }
    private static Rect rect(Element e) {
        var m = BOX.matcher(e.getAttribute("bounds"));
        if(!m.matches()) return null;
        var r = new Rect(Integer.parseInt(m.group(1)),Integer.parseInt(m.group(2)),
                         Integer.parseInt(m.group(3)),Integer.parseInt(m.group(4)));
        return r.positive()?r:null;
    }
    private static boolean owns(Element e,String pkg) {
        return e.getAttribute("package").equals(pkg) && rect(e)!=null
            && !e.getAttribute("visible-to-user").equals("false");
    }
    private static boolean matches(String actual,String expected) {
        actual=actual.trim();
        return expected.startsWith("^") ? actual.startsWith(expected.substring(1)) : actual.equals(expected);
    }
    private static boolean words(Element e,String wanted) {
        return matches(e.getAttribute("text"),wanted) || matches(e.getAttribute("content-desc"),wanted);
    }
    private static Document parse(String file) throws Exception {
        var f=DocumentBuilderFactory.newInstance();
        f.setFeature("http://apache.org/xml/features/disallow-doctype-decl",true);
        f.setFeature("http://xml.org/sax/features/external-general-entities",false);
        f.setFeature("http://xml.org/sax/features/external-parameter-entities",false);
        return f.newDocumentBuilder().parse(Path.of(file).toFile());
    }
    public static void main(String[] args) throws Exception {
        if(args.length<4) throw new IllegalArgumentException("has|tap XML package label...");
        String op=args[0],pkg=args[2];
        var nodes=parse(args[1]).getElementsByTagName("node");
        if(op.equals("surface-swipe")){
            if(args.length!=4 || !args[3].equals("android.view.SurfaceView")) System.exit(2);
            Set<String> paths=new HashSet<>();
            int count=0;
            for(int i=0;i<nodes.getLength();i++){
                var e=(Element)nodes.item(i);
                if(!owns(e,pkg) || !e.getAttribute("class").equals(args[3]) ||
                    !e.getAttribute("enabled").equals("true")) continue;
                var r=rect(e); int w=r.x2-r.x1,h=r.y2-r.y1;
                if(w<200 || h<200 || r.x1<0 || r.y1<0) System.exit(2);
                count++;
                paths.add((r.x1+w/4)+" "+(r.y1+h/4)+" "+(r.x1+3*w/4)+" "+(r.y1+3*h/4));
            }
            if(count!=1 || paths.size()!=1) System.exit(2);
            System.out.println(paths.iterator().next()); return;
        }
        if(op.equals("system-wait")){
            if(!pkg.equals("android") || args.length!=4 || !args[3].equals("System UI isn't responding")) System.exit(2);
            boolean title=false;
            Set<String> waits=new HashSet<>();
            for(int i=0;i<nodes.getLength();i++){
                var e=(Element)nodes.item(i);
                if(!owns(e,pkg)) continue;
                if(e.getAttribute("resource-id").equals("android:id/alertTitle") && words(e,args[3])) title=true;
                if(e.getAttribute("resource-id").equals("android:id/aerr_wait") && words(e,"Wait")
                    && e.getAttribute("enabled").equals("true") && e.getAttribute("clickable").equals("true")){
                    var r=rect(e);waits.add(r.x()+" "+r.y());
                }
            }
            if(!title || waits.size()!=1) System.exit(2);
            System.out.println(waits.iterator().next());return;
        }
        Set<String> discovered=new HashSet<>();
        Set<String> centers=new HashSet<>();
        for(int i=0;i<nodes.getLength();i++){
            var elem=(Element)nodes.item(i);
            if(!owns(elem,pkg))continue;
            for(int n=3;n<args.length;n++){
                if(!words(elem,args[n]))continue;
                discovered.add(args[n]);
                var r=rect(elem);
                for(Node ancestor=elem;ancestor instanceof Element a && owns(a,pkg);ancestor=ancestor.getParentNode()){
                    var owner=rect(a);
                    if(owner.contains(r.x(),r.y())&&a.getAttribute("enabled").equals("true")
                        &&a.getAttribute("clickable").equals("true")){
                        centers.add(owner.x()+" "+owner.y());break;
                    }
                }
            }
        }
        if(op.equals("has")){
            if(discovered.size()!=args.length-3) System.exit(2);
        } else if(op.equals("absent")){
            if(!discovered.isEmpty()) System.exit(2);
        } else if(op.equals("tap")){
            if(centers.size()!=1) System.exit(2);
            System.out.println(centers.iterator().next());
        } else throw new IllegalArgumentException("unknown operation");
    }
}
