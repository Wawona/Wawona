/* App Store / XcodeGen trampoline. Product lifecycle lives in Rust ios_app_main. */
extern int ios_app_main(int argc, char **argv);

int main(int argc, char **argv) {
    return ios_app_main(argc, argv);
}
