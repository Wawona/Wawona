fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert_eq!(args.len(), 5, "usage: probe plan ibc android|wear standalone|in-app");
    let watch = match args[3].as_str() { "android" => false, "wear" => true, _ => panic!("invalid platform") };
    let in_app = match args[4].as_str() { "standalone" => false, "in-app" => true, _ => panic!("invalid route") };
    let plan = std::fs::read(&args[1]).expect("plan bytes");
    let ibc = std::fs::read(&args[2]).expect("ibc bytes");
    match exact_android::exact_product_boot_probe::run(&plan, &ibc, watch, in_app) {
        Ok(()) => println!("PRODUCT_BOOT_PROBE_PASS watch={watch} in_app={in_app}"),
        Err(error) => { eprintln!("{error}"); std::process::exit(1); }
    }
}
