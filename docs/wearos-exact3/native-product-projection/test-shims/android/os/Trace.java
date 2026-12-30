package android.os;

/** JVM-test stand-in for the framework's systrace markers, which android.jar stubs out. No-op. */
public final class Trace {
    private Trace() {}
    public static boolean isEnabled() { return false; }
    public static void beginSection(String sectionName) {}
    public static void endSection() {}
}
