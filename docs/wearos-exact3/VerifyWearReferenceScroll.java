import java.nio.file.Path;
import java.util.*;
import java.util.regex.Pattern;
import javax.xml.parsers.DocumentBuilderFactory;
import org.w3c.dom.Element;
import org.w3c.dom.Node;

/** Actual watch accessibility geometry: do not use fixed coordinates or screenshot templates. */
class VerifyWearReferenceScroll {
    static final Pattern BOUNDS = Pattern.compile("\\[(\\d+),(\\d+)\\]\\[(\\d+),(\\d+)\\]");
    static final List<String> LABELS = List.of("Header","Example Title","Example Content","Example Button");
    record Box(int l,int t,int r,int b) {
        int width(){return r-l;} int height(){return b-t;}
        boolean inside(int x,int y){return l<=x&&x<r&&t<=y&&y<b;}
        long area(){return (long)width()*height();}
    }
    static Box box(Element e) {
        var m=BOUNDS.matcher(e.getAttribute("bounds"));
        if(!m.matches()) return null;
        var b=new Box(Integer.parseInt(m.group(1)),Integer.parseInt(m.group(2)),
            Integer.parseInt(m.group(3)),Integer.parseInt(m.group(4)));
        return b.width()>0&&b.height()>0?b:null;
    }
    static boolean valid(Element e,String p) {
        return p.equals(e.getAttribute("package")) && !"false".equals(e.getAttribute("visible-to-user")) && box(e)!=null;
    }
    static String words(Element e) {return (e.getAttribute("text")+" "+e.getAttribute("content-desc")).trim().replaceAll("\\s+"," ");}
    static List<Element> nodes(String path)throws Exception {
        var f=DocumentBuilderFactory.newInstance();
        f.setFeature("http://apache.org/xml/features/disallow-doctype-decl",true);
        var list=f.newDocumentBuilder().parse(Path.of(path).toFile()).getElementsByTagName("node");
        var result=new ArrayList<Element>();
        for(int i=0;i<list.getLength();i++)result.add((Element)list.item(i));
        return result;
    }
    static Map<String,Box> semantics(List<Element> nodes,String p){
        var result=new TreeMap<String,Box>();
        for(var e:nodes)if(valid(e,p))for(var label:LABELS)if(words(e).contains(label)){
            var previous=result.putIfAbsent(label,box(e));
            if(previous!=null&&!previous.equals(box(e)))throw new IllegalStateException("ambiguous native label: "+label);
        }
        return result;
    }
    public static void main(String[] a)throws Exception{
        if(a.length<3)throw new IllegalArgumentException("tap|gesture|delta package before.xml [after.xml]");
        var before=nodes(a[2]); var p=a[1];
        switch(a[0]){
            case "tap" -> {
                var result=new ArrayList<Box>();
                for(var e:before)if(valid(e,p)&&words(e).equals("Show list")){
                    var b=box(e);int x=(b.l+b.r)/2,y=(b.t+b.b)/2;
                    for(Node n=e;n instanceof Element owner;n=n.getParentNode()){
                        if(valid(owner,p)&&box(owner).inside(x,y)&&"true".equals(owner.getAttribute("enabled"))&&"true".equals(owner.getAttribute("clickable"))){result.add(b);break;}
                    }
                }
                if(result.size()!=1)throw new IllegalStateException("no unique native Show list target");
                var b=result.getFirst();System.out.printf("%d %d%n",(b.l+b.r)/2,(b.t+b.b)/2);
            }
            case "gesture" -> {
                if(semantics(before,p).isEmpty())throw new IllegalStateException("native list not visible");
                var b=before.stream().filter(e->valid(e,p)&&"true".equals(e.getAttribute("scrollable"))).map(VerifyWearReferenceScroll::box).max(Comparator.comparingLong(Box::area)).orElseThrow();
                if(b.height()<60)throw new IllegalStateException("insufficient native scrolling area");
                int x=(b.l+b.r)/2;
                System.out.printf("%d %d %d %d%n",x,b.t+b.height()*7/10,x,b.t+b.height()*3/10);
            }
            case "delta" -> {
                if(a.length!=4)throw new IllegalArgumentException("delta requires after.xml");
                var x=semantics(before,p);var y=semantics(nodes(a[3]),p);
                if(x.isEmpty()||y.isEmpty())throw new IllegalStateException("list not visible before and after");
                boolean movement=false;
                for(var label:x.keySet())if(y.containsKey(label)&&Math.abs(x.get(label).t-y.get(label).t)>=4)movement=true;
                movement|=!x.keySet().equals(y.keySet());
                if(!movement)throw new IllegalStateException("no observed native list movement");
                System.out.println("actual native semantic list movement: "+x+" -> "+y);
            }
            default -> throw new IllegalArgumentException("unknown mode");
        }
    }
}
