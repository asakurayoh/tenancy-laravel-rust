//! A loopback stand-in for a managed PostgreSQL endpoint. Only the startup
//! username changes. PostgreSQL still authenticates the client and runs all SQL.
use std::io;
use std::net::SocketAddr;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

async fn forward(mut client: TcpStream, server: SocketAddr, suffix: &str) -> io::Result<()> {
    let length = client.read_u32().await?;
    if !(9..=10000).contains(&length) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut packet = vec![0; length as usize - 4];
    client.read_exact(&mut packet).await?;
    let mut fields = packet[4..].split(|b| *b == 0);
    let mut startup = packet[..4].to_vec();
    while let Some(key) = fields.next().filter(|key| !key.is_empty()) {
        let value = fields.next().ok_or(io::ErrorKind::InvalidData)?;
        let value = if key == b"user" {
            value
                .strip_suffix(suffix.as_bytes())
                .ok_or(io::ErrorKind::InvalidData)?
        } else {
            value
        };
        startup.extend_from_slice(key);
        startup.push(0);
        startup.extend_from_slice(value);
        startup.push(0);
    }
    startup.push(0);
    let mut upstream = TcpStream::connect(server).await?;
    upstream.write_u32((startup.len() + 4) as u32).await?;
    upstream.write_all(&startup).await?;
    tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
    Ok(())
}

pub async fn listen(server: SocketAddr, suffix: &'static str) -> io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            tokio::spawn(forward(client, server, suffix));
        }
    });
    Ok(port)
}
