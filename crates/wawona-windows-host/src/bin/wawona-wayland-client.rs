//! Lab Wayland client. Speaks the Wayland wire protocol to wawona-windows-host
//! and commits wl_shm frames. Not product chrome.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-wayland-client runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
use std::io::{Read, Write};
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
use socket2::{Domain, SockAddr, Socket, Type};

const START_WIDTH: u32 = 640;
const START_HEIGHT: u32 = 480;

#[cfg(windows)]
fn main() {
    if let Err(err) = run() {
        eprintln!("wawona-wayland-client: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let root = runtime_dir();
    let socket_path = std::env::var_os("WWN_WAYLAND_DISPLAY")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("wayland-0"));
    let pool_path = std::env::var_os("WWN_WAYLAND_SHM")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("wayland.shm"));
    if let Some(parent) = pool_path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    std::fs::write(&pool_path, vec![0u8; pool_bytes(START_WIDTH, START_HEIGHT)])
        .map_err(|err| err.to_string())?;

    let mut stream = connect(&socket_path)?;
    let mut ids = Ids::new();
    let registry = ids.alloc();
    send(&mut stream, 1, 1, &registry.to_ne_bytes())?;
    let sync = ids.alloc();
    send(&mut stream, 1, 0, &sync.to_ne_bytes())?;

    let mut compositor = 0u32;
    let mut shm = 0u32;
    let mut wm = 0u32;
    let mut seat = 0u32;
    let mut decoration = 0u32;
    let mut activation = 0u32;
    let mut data_manager = 0u32;
    let mut output_manager = 0u32;
    let mut viewporter = 0u32;
    let mut fractional = 0u32;
    let mut cursor_shapes = 0u32;
    let mut text_manager = 0u32;
    let mut output = 0u32;
    let pointer;
    let keyboard;
    let mut configured = false;
    let mut view = View {
        width: START_WIDTH,
        height: START_HEIGHT,
        ..View::default()
    };
    let mut reader = Reader::default();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline
        && (compositor == 0
            || shm == 0
            || wm == 0
            || seat == 0
            || decoration == 0
            || activation == 0
            || data_manager == 0
            || output_manager == 0
            || viewporter == 0
            || fractional == 0
            || cursor_shapes == 0
            || text_manager == 0
            || output == 0)
    {
        for event in reader.pump(&mut stream)? {
            if event.object == registry && event.opcode == 0 {
                let name = u32_at(&event.payload, 0)?;
                let (iface, next) = string_at(&event.payload, 4)?;
                let _version = u32_at(&event.payload, next)?;
                if !matches!(
                    iface.as_str(),
                    "wl_compositor"
                        | "wl_shm"
                        | "xdg_wm_base"
                        | "wl_seat"
                        | "wl_output"
                        | "zxdg_decoration_manager_v1"
                        | "xdg_activation_v1"
                        | "wl_data_device_manager"
                        | "zxdg_output_manager_v1"
                        | "wp_viewporter"
                        | "wp_fractional_scale_manager_v1"
                        | "wp_cursor_shape_manager_v1"
                        | "zwp_text_input_manager_v3"
                ) {
                    continue;
                }
                let id = ids.alloc();
                let mut bind = Vec::new();
                bind.extend_from_slice(&name.to_ne_bytes());
                put_string(&mut bind, &iface);
                bind.extend_from_slice(&1u32.to_ne_bytes());
                bind.extend_from_slice(&id.to_ne_bytes());
                send(&mut stream, registry, 0, &bind)?;
                match iface.as_str() {
                    "wl_compositor" => compositor = id,
                    "wl_shm" => shm = id,
                    "xdg_wm_base" => wm = id,
                    "wl_seat" => seat = id,
                    "wl_output" => output = id,
                    "zxdg_decoration_manager_v1" => decoration = id,
                    "xdg_activation_v1" => activation = id,
                    "wl_data_device_manager" => data_manager = id,
                    "zxdg_output_manager_v1" => output_manager = id,
                    "wp_viewporter" => viewporter = id,
                    "wp_fractional_scale_manager_v1" => fractional = id,
                    "wp_cursor_shape_manager_v1" => cursor_shapes = id,
                    "zwp_text_input_manager_v3" => text_manager = id,
                    _ => continue,
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if compositor == 0
        || shm == 0
        || wm == 0
        || seat == 0
        || decoration == 0
        || activation == 0
        || data_manager == 0
        || output_manager == 0
        || viewporter == 0
        || fractional == 0
        || cursor_shapes == 0
        || text_manager == 0
        || output == 0
    {
        return Err("compositor did not advertise the Windows present globals".into());
    }
    pointer = ids.alloc();
    send(&mut stream, seat, 0, &pointer.to_ne_bytes())?;
    keyboard = ids.alloc();
    send(&mut stream, seat, 1, &keyboard.to_ne_bytes())?;

    let surface = ids.alloc();
    send(&mut stream, compositor, 0, &surface.to_ne_bytes())?;
    let xdg = ids.alloc();
    let mut get_xdg = Vec::new();
    get_xdg.extend_from_slice(&xdg.to_ne_bytes());
    get_xdg.extend_from_slice(&surface.to_ne_bytes());
    send(&mut stream, wm, 2, &get_xdg)?;
    let toplevel = ids.alloc();
    send(&mut stream, xdg, 1, &toplevel.to_ne_bytes())?;
    let mut title = Vec::new();
    put_string(&mut title, "Wayland client");
    send(&mut stream, toplevel, 2, &title)?;
    let mut decor_obj = 0u32;
    if decoration != 0 {
        decor_obj = ids.alloc();
        let mut get_decor = Vec::new();
        get_decor.extend_from_slice(&decor_obj.to_ne_bytes());
        get_decor.extend_from_slice(&toplevel.to_ne_bytes());
        send(&mut stream, decoration, 1, &get_decor)?;
    }
    let data_device = ids.alloc();
    let mut get_device = Vec::new();
    get_device.extend_from_slice(&data_device.to_ne_bytes());
    get_device.extend_from_slice(&seat.to_ne_bytes());
    send(&mut stream, data_manager, 1, &get_device)?;
    let xdg_output = ids.alloc();
    let mut get_xdg_output = Vec::new();
    get_xdg_output.extend_from_slice(&xdg_output.to_ne_bytes());
    get_xdg_output.extend_from_slice(&output.to_ne_bytes());
    send(&mut stream, output_manager, 1, &get_xdg_output)?;
    let viewport = ids.alloc();
    let mut get_viewport = Vec::new();
    get_viewport.extend_from_slice(&viewport.to_ne_bytes());
    get_viewport.extend_from_slice(&surface.to_ne_bytes());
    send(&mut stream, viewporter, 1, &get_viewport)?;
    let scale = ids.alloc();
    let mut get_scale = Vec::new();
    get_scale.extend_from_slice(&scale.to_ne_bytes());
    get_scale.extend_from_slice(&surface.to_ne_bytes());
    send(&mut stream, fractional, 1, &get_scale)?;
    let cursor_device = ids.alloc();
    let mut get_cursor = Vec::new();
    get_cursor.extend_from_slice(&cursor_device.to_ne_bytes());
    get_cursor.extend_from_slice(&pointer.to_ne_bytes());
    send(&mut stream, cursor_shapes, 1, &get_cursor)?;
    let text_input = ids.alloc();
    let mut get_text = Vec::new();
    get_text.extend_from_slice(&text_input.to_ne_bytes());
    get_text.extend_from_slice(&seat.to_ne_bytes());
    send(&mut stream, text_manager, 1, &get_text)?;
    send(&mut stream, text_input, 1, &[])?;
    send(&mut stream, text_input, 7, &[])?;
    let mut token_name = String::new();
    if activation != 0 {
        let token = ids.alloc();
        send(&mut stream, activation, 1, &token.to_ne_bytes())?;
        send(&mut stream, token, 3, &[])?;
        let token_deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < token_deadline && token_name.is_empty() {
            for event in reader.pump(&mut stream)? {
                if event.object == token && event.opcode == 0 {
                    token_name = string_at(&event.payload, 0)?.0;
                }
                handle_host_event(
                    &mut stream,
                    &event,
                    wm,
                    decor_obj,
                    data_device,
                    scale,
                    xdg_output,
                    &mut view,
                )?;
            }
            if token_name.is_empty() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        if token_name.is_empty() {
            return Err("activation token was not issued".into());
        }
        let mut activate = Vec::new();
        put_string(&mut activate, &token_name);
        activate.extend_from_slice(&surface.to_ne_bytes());
        send(&mut stream, activation, 2, &activate)?;
    }
    send(&mut stream, surface, 6, &[])?;

    let mut pool = ids.alloc();
    let mut buffer = ids.alloc();
    create_buffer(&mut stream, shm, pool, buffer, view.width, view.height)?;
    let mut buffer_size = (view.width, view.height);

    let start = Instant::now();
    let mut seq = 0u64;
    loop {
        for event in reader.pump(&mut stream)? {
            if event.object == xdg && event.opcode == 0 {
                let serial = u32_at(&event.payload, 0)?;
                send(&mut stream, xdg, 4, &serial.to_ne_bytes())?;
                configured = true;
            }
            handle_host_event(
                &mut stream,
                &event,
                wm,
                decor_obj,
                data_device,
                scale,
                xdg_output,
                &mut view,
            )?;
            apply_input(&event, pointer, keyboard, toplevel, &mut view)?;
        }
        if configured && (view.width, view.height) != buffer_size {
            pool = ids.alloc();
            buffer = ids.alloc();
            create_buffer(&mut stream, shm, pool, buffer, view.width, view.height)?;
            buffer_size = (view.width, view.height);
        }
        if !configured {
            if start.elapsed() > Duration::from_secs(5) {
                return Err("no xdg configure".into());
            }
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        seq += 1;
        let pixels = paint(seq, &view);
        std::fs::write(&pool_path, &pixels).map_err(|err| err.to_string())?;
        let callback = ids.alloc();
        send(&mut stream, surface, 3, &callback.to_ne_bytes())?;
        let mut attach = Vec::new();
        attach.extend_from_slice(&buffer.to_ne_bytes());
        attach.extend_from_slice(&0i32.to_ne_bytes());
        attach.extend_from_slice(&0i32.to_ne_bytes());
        send(&mut stream, surface, 1, &attach)?;
        let mut damage = Vec::new();
        for value in [0i32, 0, view.width as i32, view.height as i32] {
            damage.extend_from_slice(&value.to_ne_bytes());
        }
        send(&mut stream, surface, 2, &damage)?;
        send(&mut stream, surface, 6, &[])?;
        let frame_deadline = Instant::now() + Duration::from_secs(2);
        let mut done = false;
        while Instant::now() < frame_deadline && !done {
            for event in reader.pump(&mut stream)? {
                if event.object == callback && event.opcode == 0 {
                    done = true;
                }
                handle_host_event(
                    &mut stream,
                    &event,
                    wm,
                    decor_obj,
                    data_device,
                    scale,
                    xdg_output,
                    &mut view,
                )?;
                apply_input(&event, pointer, keyboard, toplevel, &mut view)?;
            }
            if !done {
                std::thread::sleep(Duration::from_millis(4));
            }
        }
        std::thread::sleep(Duration::from_millis(33));
    }
}

fn connect(path: &PathBuf) -> Result<Socket, String> {
    let mut last = String::new();
    for _ in 0..50 {
        match Socket::new(Domain::UNIX, Type::STREAM, None).and_then(|socket| {
            socket.connect(&SockAddr::unix(path)?)?;
            Ok(socket)
        }) {
            Ok(socket) => {
                socket
                    .set_read_timeout(Some(Duration::from_millis(20)))
                    .map_err(|err| err.to_string())?;
                return Ok(socket);
            }
            Err(err) => {
                last = err.to_string();
                std::thread::sleep(Duration::from_millis(40));
            }
        }
    }
    Err(format!("connect {}: {last}", path.display()))
}

fn runtime_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Wawona");
    }
    std::env::temp_dir().join("Wawona")
}

#[derive(Default)]
struct View {
    x: i32,
    y: i32,
    clicks: u32,
    key: u32,
    width: u32,
    height: u32,
    decor: u32,
    scale: u32,
    data: u32,
    output_w: i32,
}

fn handle_host_event(
    stream: &mut Socket,
    event: &Event,
    wm: u32,
    decor: u32,
    data_device: u32,
    scale: u32,
    xdg_output: u32,
    view: &mut View,
) -> Result<(), String> {
    if event.object == wm && event.opcode == 0 {
        let serial = u32_at(&event.payload, 0)?;
        send(stream, wm, 3, &serial.to_ne_bytes())?;
    } else if decor != 0 && event.object == decor && event.opcode == 0 {
        view.decor = u32_at(&event.payload, 0)?;
    } else if event.object == data_device && event.opcode == 5 {
        view.data = 1;
    } else if event.object == scale && event.opcode == 0 {
        view.scale = u32_at(&event.payload, 0)?;
    } else if event.object == xdg_output && event.opcode == 1 {
        view.output_w = i32_at(&event.payload, 0)?;
    }
    Ok(())
}

fn apply_input(
    event: &Event,
    pointer: u32,
    keyboard: u32,
    toplevel: u32,
    view: &mut View,
) -> Result<(), String> {
    if event.object == pointer && event.opcode == 0 {
        view.x = fixed_at(&event.payload, 8)?;
        view.y = fixed_at(&event.payload, 12)?;
    } else if event.object == pointer && event.opcode == 2 {
        view.x = fixed_at(&event.payload, 4)?;
        view.y = fixed_at(&event.payload, 8)?;
    } else if event.object == pointer && event.opcode == 3 {
        let state = u32_at(&event.payload, 12)?;
        if state == 1 {
            view.clicks = view.clicks.saturating_add(1);
        }
    } else if event.object == keyboard && event.opcode == 3 {
        let state = u32_at(&event.payload, 12)?;
        if state == 1 {
            view.key = u32_at(&event.payload, 8)?;
        }
    } else if event.object == toplevel && event.opcode == 0 {
        let width = i32_at(&event.payload, 0)?;
        let height = i32_at(&event.payload, 4)?;
        if width > 0 && height > 0 {
            view.width = width as u32;
            view.height = height as u32;
        }
    } else if event.object == toplevel && event.opcode == 1 {
        return Err("compositor closed the toplevel".into());
    }
    Ok(())
}

fn fixed_at(payload: &[u8], at: usize) -> Result<i32, String> {
    let bytes = payload.get(at..at + 4).ok_or("short fixed")?;
    let raw = i32::from_ne_bytes(bytes.try_into().map_err(|_| "short fixed")?);
    Ok(raw / 256)
}

fn pool_bytes(width: u32, height: u32) -> usize {
    width as usize * height as usize * 4
}

fn create_buffer(
    stream: &mut Socket,
    shm: u32,
    pool: u32,
    buffer: u32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let bytes = pool_bytes(width, height) as u32;
    let mut create_pool = Vec::new();
    create_pool.extend_from_slice(&pool.to_ne_bytes());
    create_pool.extend_from_slice(&bytes.to_ne_bytes());
    send(stream, shm, 0, &create_pool)?;
    let stride = width * 4;
    let mut create_buffer = Vec::new();
    for value in [buffer, 0, width, height, stride, 0] {
        create_buffer.extend_from_slice(&value.to_ne_bytes());
    }
    send(stream, pool, 0, &create_buffer)
}

fn i32_at(payload: &[u8], at: usize) -> Result<i32, String> {
    let bytes = payload.get(at..at + 4).ok_or("short event")?;
    Ok(i32::from_ne_bytes(
        bytes.try_into().map_err(|_| "short event")?,
    ))
}

fn paint(seq: u64, view: &View) -> Vec<u8> {
    let width = view.width.max(1);
    let height = view.height.max(1);
    let stride = width * 4;
    let mut pixels = vec![0u8; pool_bytes(width, height)];
    let bar = ((seq * 6) as u32) % width;
    for y in 0..height {
        for x in 0..width {
            let i = (y * stride + x * 4) as usize;
            let on_bar = x.abs_diff(bar) < 10;
            let (b, g, r) = if on_bar {
                (40, 160, 255)
            } else if y < 48 {
                (48, 36, 28)
            } else {
                (92, 64, 36)
            };
            pixels[i] = b;
            pixels[i + 1] = g;
            pixels[i + 2] = r;
            pixels[i + 3] = 0xff;
        }
    }
    draw_text(&mut pixels, width, height, 24, 80, "WAYLAND CLIENT", 6);
    draw_text(
        &mut pixels,
        width,
        height,
        24,
        150,
        &format!("FRAME {seq}"),
        4,
    );
    draw_text(
        &mut pixels,
        width,
        height,
        24,
        210,
        &format!("SIZE {width} {height}"),
        3,
    );
    draw_text(
        &mut pixels,
        width,
        height,
        24,
        250,
        &format!("PTR {} {}", view.x.max(0), view.y.max(0)),
        3,
    );
    draw_text(
        &mut pixels,
        width,
        height,
        24,
        290,
        &format!("CLICK {}", view.clicks),
        3,
    );
    draw_text(
        &mut pixels,
        width,
        height,
        24,
        330,
        &format!("KEY {}", view.key),
        3,
    );
    draw_text(
        &mut pixels,
        width,
        height,
        24,
        370,
        &format!("DECOR {}", view.decor),
        3,
    );
    if height > 430 {
        draw_text(
            &mut pixels,
            width,
            height,
            24,
            410,
            &format!("SCALE {} DATA {} OUT {}", view.scale, view.data, view.output_w),
            3,
        );
    }
    draw_cross(&mut pixels, width, height, view.x, view.y);
    pixels
}

fn draw_cross(pixels: &mut [u8], width: u32, height: u32, x: i32, y: i32) {
    if x <= 0 && y <= 0 {
        return;
    }
    for delta in -8..=8 {
        plot(pixels, width, height, x + delta, y, 40, 220, 255);
        plot(pixels, width, height, x, y + delta, 40, 220, 255);
    }
}

fn plot(pixels: &mut [u8], width: u32, height: u32, x: i32, y: i32, b: u8, g: u8, r: u8) {
    if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
        return;
    }
    let stride = width * 4;
    let i = (y as u32 * stride + x as u32 * 4) as usize;
    pixels[i] = b;
    pixels[i + 1] = g;
    pixels[i + 2] = r;
    pixels[i + 3] = 0xff;
}

fn draw_text(pixels: &mut [u8], width: u32, height: u32, x0: u32, y0: u32, text: &str, scale: u32) {
    let stride = width * 4;
    let mut x = x0;
    for ch in text.chars() {
        let glyph = glyph(ch);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let x = x + col * scale + dx;
                        let y = y0 + row as u32 * scale + dy;
                        if x >= width || y >= height {
                            continue;
                        }
                        let i = (y * stride + x * 4) as usize;
                        pixels[i] = 255;
                        pixels[i + 1] = 255;
                        pixels[i + 2] = 255;
                        pixels[i + 3] = 255;
                    }
                }
            }
        }
        x += 6 * scale;
    }
}

fn glyph(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'C' => [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
        'D' => [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e],
        'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        'I' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'P' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        'S' => [0x0e, 0x11, 0x10, 0x0e, 0x01, 0x11, 0x0e],
        'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1b, 0x11],
        'Y' => [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
        '0' => [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1f],
        '3' => [0x1f, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0e],
        '4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        '5' => [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
        '6' => [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        '7' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        '9' => [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
        ' ' => [0, 0, 0, 0, 0, 0, 0],
        _ => [0x1f, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1f],
    }
}

struct Ids(u32);
impl Ids {
    fn new() -> Self {
        Self(2)
    }
    fn alloc(&mut self) -> u32 {
        let id = self.0;
        self.0 += 1;
        id
    }
}

struct Event {
    object: u32,
    opcode: u16,
    payload: Vec<u8>,
}

#[derive(Default)]
struct Reader {
    buf: Vec<u8>,
}

impl Reader {
    fn pump(&mut self, stream: &mut Socket) -> Result<Vec<Event>, String> {
        let mut tmp = [0u8; 4096];
        match stream.read(&mut tmp) {
            Ok(0) => return Err("compositor closed the socket".into()),
            Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut
                    || err.raw_os_error() == Some(10060) => {}
            Err(err) => return Err(err.to_string()),
        }
        let mut events = Vec::new();
        while self.buf.len() >= 8 {
            let object = u32::from_ne_bytes(self.buf[0..4].try_into().map_err(|_| "short event")?);
            let word = u32::from_ne_bytes(self.buf[4..8].try_into().map_err(|_| "short event")?);
            let size = (word >> 16) as usize;
            if size < 8 || self.buf.len() < size {
                break;
            }
            events.push(Event {
                object,
                opcode: (word & 0xffff) as u16,
                payload: self.buf[8..size].to_vec(),
            });
            self.buf.drain(..size);
        }
        Ok(events)
    }
}

fn send(stream: &mut Socket, object: u32, opcode: u16, payload: &[u8]) -> Result<(), String> {
    let size = (8 + payload.len()) as u32;
    let mut msg = Vec::with_capacity(size as usize);
    msg.extend_from_slice(&object.to_ne_bytes());
    msg.extend_from_slice(&((size << 16) | u32::from(opcode)).to_ne_bytes());
    msg.extend_from_slice(payload);
    stream.write_all(&msg).map_err(|err| err.to_string())
}

fn u32_at(payload: &[u8], at: usize) -> Result<u32, String> {
    let bytes = payload.get(at..at + 4).ok_or("short event")?;
    Ok(u32::from_ne_bytes(
        bytes.try_into().map_err(|_| "short event")?,
    ))
}

fn string_at(payload: &[u8], at: usize) -> Result<(String, usize), String> {
    let len = u32_at(payload, at)? as usize;
    let start = at + 4;
    let bytes = payload.get(start..start + len).ok_or("short string")?;
    let text = String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or(&[])).into_owned();
    Ok((text, start + ((len + 3) & !3)))
}

fn put_string(buf: &mut Vec<u8>, text: &str) {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    buf.extend_from_slice(&(bytes.len() as u32).to_ne_bytes());
    buf.extend_from_slice(&bytes);
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}
