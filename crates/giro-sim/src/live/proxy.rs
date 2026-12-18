//! Transparent TCP links between the simulated clients and the TLS broker.

use std::{collections::HashMap, io, net::IpAddr, sync::Arc, time::Duration};
use tokio::{
    io::copy_bidirectional,
    net::{TcpListener, TcpStream},
    sync::watch,
    time::sleep,
};

#[derive(Clone)]
pub struct Proxies {
    switches: Arc<HashMap<String, watch::Sender<bool>>>,
}

impl Proxies {
    /// Returns false for an unknown link. Repeating a command preserves live sessions.
    #[must_use]
    pub fn set(&self, link: &str, enabled: bool) -> bool {
        let Some(switch) = self.switches.get(link) else {
            return false;
        };
        switch.send_if_modified(|current| std::mem::replace(current, enabled) != enabled);
        true
    }

    #[must_use]
    pub fn enabled(&self, link: &str) -> bool {
        let selected = self
            .switches
            .get(link)
            .is_some_and(|switch| *switch.borrow());
        selected && *self.switches["broker"].borrow()
    }
}

/// Bind the server link on the base port and the beds on consecutive ports.
///
/// # Errors
/// Returns an error for an invalid IP, an invalid port range, or a failed bind.
pub async fn start(bind: &str, base_port: u16, broker: &str, beds: u8) -> io::Result<Proxies> {
    let ip: IpAddr = bind.parse().map_err(io::Error::other)?;
    if base_port == 0 || base_port.checked_add(u16::from(beds)).is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid proxy port range",
        ));
    }

    // Bind everything before spawning so a partial failure releases every port.
    let mut listeners = Vec::new();
    for index in 0..=beds {
        let listener = TcpListener::bind((ip, base_port + u16::from(index))).await?;
        listeners.push(listener);
    }
    let broker = Arc::<str>::from(broker);
    let (global, online) = watch::channel(true);
    let mut switches = HashMap::from([("broker".to_owned(), global)]);
    for (index, listener) in listeners.into_iter().enumerate() {
        let name = if index == 0 {
            "server".to_owned()
        } else {
            format!("bed-{index:02}")
        };
        let (switch, link) = watch::channel(true);
        switches.insert(name, switch);
        tokio::spawn(listen(listener, broker.clone(), online.clone(), link));
    }
    Ok(Proxies {
        switches: Arc::new(switches),
    })
}

async fn listen(
    listener: TcpListener,
    broker: Arc<str>,
    mut online: watch::Receiver<bool>,
    mut link: watch::Receiver<bool>,
) {
    loop {
        let incoming = tokio::select! {
            change = online.changed() => {
                if change.is_err() {
                    return; // Last controller dropped.
                }
                continue;
            }
            incoming = listener.accept() => incoming,
        };
        let Ok((client, _)) = incoming else {
            sleep(Duration::from_millis(100)).await;
            continue;
        };
        if !*online.borrow_and_update() || !*link.borrow_and_update() {
            continue; // Drop the socket without reaching the broker.
        }
        tokio::spawn(forward(
            client,
            broker.clone(),
            online.clone(),
            link.clone(),
        ));
    }
}

async fn forward(
    mut client: TcpStream,
    broker: Arc<str>,
    mut online: watch::Receiver<bool>,
    mut link: watch::Receiver<bool>,
) {
    // Receivers remember the version at accept time. Even a rapid off/on cancels
    // the entire session, including any pending DNS lookup or upstream connect.
    tokio::select! {
        biased;
        _ = online.changed() => {}
        _ = link.changed() => {}
        _ = async {
            let mut upstream = TcpStream::connect(&*broker).await?;
            copy_bidirectional(&mut client, &mut upstream).await
        } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        time::timeout,
    };

    const LOCALHOST: &str = "127.0.0.1";

    async fn fixture() -> (Proxies, u16) {
        let echo = TcpListener::bind((LOCALHOST, 0)).await.unwrap();
        let broker = echo.local_addr().unwrap().to_string();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = echo.accept().await {
                tokio::spawn(async move {
                    let (mut reader, mut writer) = stream.split();
                    let _ = tokio::io::copy(&mut reader, &mut writer).await;
                });
            }
        });

        // The OS can allocate a free port, but not a contiguous block of three.
        for _ in 0..16 {
            let probe = TcpListener::bind((LOCALHOST, 0)).await.unwrap();
            let port = probe.local_addr().unwrap().port();
            drop(probe);
            if port > u16::MAX - 2 {
                continue;
            }
            match start(LOCALHOST, port, &broker, 2).await {
                Ok(controls) => return (controls, port),
                Err(error) if error.kind() == io::ErrorKind::AddrInUse => {}
                Err(error) => panic!("failed to start proxy: {error}"),
            }
        }
        panic!("failed to find a block of three local ports");
    }

    async fn ping(stream: &mut TcpStream) {
        let data = [0x16, 0x03, 0x01, 0x00, 0xff];
        stream.write_all(&data).await.unwrap();
        let mut reply = [0; 5];
        stream.read_exact(&mut reply).await.unwrap();
        assert_eq!(reply, data);
    }

    async fn connect(port: u16) -> TcpStream {
        let mut stream = TcpStream::connect((LOCALHOST, port)).await.unwrap();
        ping(&mut stream).await;
        stream
    }

    async fn assert_closed(mut stream: TcpStream) {
        match stream.read(&mut [0_u8]).await {
            Ok(0) => {}
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
            result => panic!("expected a closed connection, got {result:?}"),
        }
    }

    #[tokio::test]
    async fn cut_closes_open_sessions_and_blocks_new_ones() {
        timeout(Duration::from_secs(5), async {
            let (controls, port) = fixture().await;
            let mut server = connect(port).await;
            let first = connect(port + 1).await;
            let second = connect(port + 1).await;
            let mut neighbor = connect(port + 2).await;
            let panel = controls.clone();
            assert!(panel.set("bed-01", false));
            assert!(!controls.enabled("bed-01"));
            assert_closed(first).await;
            assert_closed(second).await;
            assert_closed(TcpStream::connect((LOCALHOST, port + 1)).await.unwrap()).await;
            ping(&mut server).await;
            ping(&mut neighbor).await;
            assert!(panel.set("bed-01", true));
            let mut restored = connect(port + 1).await;
            assert!(panel.set("bed-01", true));
            ping(&mut restored).await;
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn broker_outage_preserves_individual_choices() {
        timeout(Duration::from_secs(5), async {
            let (controls, port) = fixture().await;
            let server = connect(port).await;
            let bed = connect(port + 1).await;
            assert!(!controls.set("bed-03", true));
            assert!(!controls.enabled("bed-1"));
            assert!(controls.set("bed-02", false));
            assert!(controls.set("broker", false));
            assert!(!controls.enabled("broker"));
            assert!(!controls.enabled("bed-01"));
            assert!(!controls.enabled("server"));
            assert_closed(server).await;
            assert_closed(bed).await;
            assert!(controls.set("server", false));
            assert!(controls.set("broker", true));
            assert!(controls.enabled("bed-01"));
            assert!(!controls.enabled("bed-02"));
            assert!(!controls.enabled("server"));
            assert_closed(TcpStream::connect((LOCALHOST, port)).await.unwrap()).await;
            let restored = connect(port + 1).await;
            assert!(controls.set("broker", false));
            assert!(controls.set("broker", true));
            assert_closed(restored).await;
            connect(port + 1).await;
        })
        .await
        .unwrap();
    }
}
