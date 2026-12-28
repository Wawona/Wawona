//! Link-only acceptance harness for the actual encrypted transport, including
//! both crypto and WebSocket code. Not a shipped CLI or credential provider.
//! Native product sessions use Keychain/Keystore rather than these fixture args.
use wawona_ssh::BridgeTunnel;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The example is only run in isolated fixtures with generated keys. It is
    // deliberately not a product command or a way to access a user host.
    let mut args = std::env::args().skip(1);
    let endpoint = args.next().ok_or("fixture endpoint required")?.parse()?;
    let host =
        russh::keys::load_secret_key(args.next().ok_or("fixture host key path required")?, None)?;
    let user =
        russh::keys::load_secret_key(args.next().ok_or("fixture user key path required")?, None)?;
    let username = args.next().ok_or("fixture username required")?;
    let port = args.next().ok_or("fixture bridge port required")?.parse()?;
    let grant = std::env::var("WAWONA_FIXTURE_GRANT")?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async move {
            let mut transport =
                BridgeTunnel::connect(endpoint, &username, host.public_key().clone(), user, port)
                    .await?;
            let mut websocket = transport.websocket("apple-container", &grant).await?;
            websocket
                .close(None)
                .await
                .map_err(|_| wawona_ssh::Error::WebSocket)?;
            drop(websocket);
            transport.close().await
        })?;
    Ok(())
}
