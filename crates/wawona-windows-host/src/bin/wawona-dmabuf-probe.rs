//! Bind `zwp_linux_dmabuf_v1` and print every format or modifier the host sends.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-dmabuf-probe runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(err) = probe::run() {
        eprintln!("wawona-dmabuf-probe: {err}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod probe {
    use wayland_client::protocol::wl_registry;
    use wayland_client::{Connection, Dispatch, QueueHandle};
    use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1;

    struct State {
        formats: u32,
        modifiers: u32,
        bound: bool,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for State {
        fn event(
            state: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
            {
                if interface == "zwp_linux_dmabuf_v1" {
                    println!("bind zwp_linux_dmabuf_v1 version={version}");
                    registry.bind::<zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1, _, _>(
                        name,
                        version.min(3),
                        qh,
                        (),
                    );
                    state.bound = true;
                }
            }
        }
    }

    impl Dispatch<zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1, ()> for State {
        fn event(
            state: &mut Self,
            _: &zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
            event: zwp_linux_dmabuf_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                zwp_linux_dmabuf_v1::Event::Format { format } => {
                    state.formats += 1;
                    println!("format=0x{format:08x}");
                }
                zwp_linux_dmabuf_v1::Event::Modifier {
                    format,
                    modifier_hi,
                    modifier_lo,
                } => {
                    state.modifiers += 1;
                    println!("modifier format=0x{format:08x} hi={modifier_hi} lo={modifier_lo}");
                }
                _ => {}
            }
        }
    }

    pub fn run() -> Result<(), String> {
        let conn = Connection::connect_to_env().map_err(|err| err.to_string())?;
        let mut queue = conn.new_event_queue();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut state = State {
            formats: 0,
            modifiers: 0,
            bound: false,
        };
        queue.roundtrip(&mut state).map_err(|err| err.to_string())?;
        queue.roundtrip(&mut state).map_err(|err| err.to_string())?;
        if !state.bound {
            return Err("zwp_linux_dmabuf_v1 was not advertised".into());
        }
        println!("formats={} modifiers={}", state.formats, state.modifiers);
        if state.formats != 0 || state.modifiers != 0 {
            return Err("Windows advertised a dmabuf format it cannot import".into());
        }
        Ok(())
    }
}
