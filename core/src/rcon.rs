use crate::error::{CoreError, Result};
use crate::manifest::sha256_hex;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

const SERVERDATA_AUTH: i32 = 3;
const SERVERDATA_AUTH_RESPONSE: i32 = 2;
const SERVERDATA_EXECCOMMAND: i32 = 2;
const SERVERDATA_RESPONSE_VALUE: i32 = 0;

/// Generate a random per-session hex password for ephemeral headless runner RCON sessions.
pub fn generate_session_rcon_password() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let seed = format!("{nanos}:{pid}:{:p}", &nanos);
    sha256_hex(seed.as_bytes())[..24].to_string()
}

/// Bind an ephemeral port strictly on `127.0.0.1` and return its port number.
pub fn find_ephemeral_localhost_port() -> Result<u16> {
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))?;
    Ok(listener.local_addr()?.port())
}

/// Lightweight Minecraft / Source RCON binary TCP client strictly bound to `127.0.0.1`.
pub struct RconClient {
    stream: TcpStream,
    next_id: i32,
    io_timeout: Duration,
}

impl RconClient {
    /// Connect and authenticate to a localhost-only (`127.0.0.1`) Minecraft RCON server.
    pub async fn connect_localhost(port: u16, password: &str) -> Result<Self> {
        let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        let io_timeout = Duration::from_secs(5);
        let stream = timeout(io_timeout, TcpStream::connect(addr))
            .await
            .map_err(|_| CoreError::Other(format!("RCON connection to 127.0.0.1:{port} timed out.")))?
            .map_err(|e| CoreError::Other(format!("RCON connect to 127.0.0.1:{port} failed: {e}")))?;

        let mut client = Self {
            stream,
            next_id: 1,
            io_timeout,
        };
        client.authenticate(password).await?;
        Ok(client)
    }

    async fn authenticate(&mut self, password: &str) -> Result<()> {
        let req_id = self.alloc_id();
        self.write_packet(req_id, SERVERDATA_AUTH, password).await?;

        // Some RCON servers send an empty RESPONSE_VALUE packet before AUTH_RESPONSE
        for _ in 0..2 {
            let (resp_id, resp_type, _body) = self.read_packet().await?;
            if resp_id == -1 {
                return Err(CoreError::Other(
                    "RCON authentication failed (invalid password).".to_string(),
                ));
            }
            if resp_type == SERVERDATA_AUTH_RESPONSE && resp_id == req_id {
                return Ok(());
            }
            if resp_type == SERVERDATA_RESPONSE_VALUE {
                continue;
            }
        }
        Err(CoreError::Other(
            "RCON authentication did not receive a valid auth response.".to_string(),
        ))
    }

    /// Execute a single Minecraft console command via RCON and return its text response.
    pub async fn send_command(&mut self, cmd: &str) -> Result<String> {
        let cleaned = cmd.trim().trim_start_matches('/');
        if cleaned.is_empty() {
            return Err(CoreError::Other("RCON command cannot be empty.".to_string()));
        }
        let req_id = self.alloc_id();
        self.write_packet(req_id, SERVERDATA_EXECCOMMAND, cleaned)
            .await?;
        let (resp_id, _resp_type, body) = self.read_packet().await?;
        if resp_id != req_id {
            return Err(CoreError::Other(format!(
                "RCON response ID mismatch (expected {req_id}, got {resp_id})."
            )));
        }
        Ok(body)
    }

    fn alloc_id(&mut self) -> i32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        id
    }

    async fn write_packet(&mut self, id: i32, ptype: i32, body: &str) -> Result<()> {
        let payload = body.as_bytes();
        let len = (4 + 4 + payload.len() + 2) as i32;
        let mut buf = Vec::with_capacity((len + 4) as usize);
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&id.to_le_bytes());
        buf.extend_from_slice(&ptype.to_le_bytes());
        buf.extend_from_slice(payload);
        buf.extend_from_slice(&[0u8, 0u8]);

        timeout(self.io_timeout, self.stream.write_all(&buf))
            .await
            .map_err(|_| CoreError::Other("RCON write timed out.".to_string()))?
            .map_err(|e| CoreError::Other(format!("RCON write failed: {e}")))?;
        Ok(())
    }

    async fn read_packet(&mut self) -> Result<(i32, i32, String)> {
        let mut len_buf = [0u8; 4];
        timeout(self.io_timeout, self.stream.read_exact(&mut len_buf))
            .await
            .map_err(|_| CoreError::Other("RCON read timed out.".to_string()))?
            .map_err(|e| CoreError::Other(format!("RCON read length failed: {e}")))?;
        let len = i32::from_le_bytes(len_buf);
        if !(10..=1_048_576).contains(&len) {
            return Err(CoreError::Other(format!("Invalid RCON packet length: {len}")));
        }

        let mut data = vec![0u8; len as usize];
        timeout(self.io_timeout, self.stream.read_exact(&mut data))
            .await
            .map_err(|_| CoreError::Other("RCON body read timed out.".to_string()))?
            .map_err(|e| CoreError::Other(format!("RCON read body failed: {e}")))?;

        let id = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let ptype = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        let body_end = data.len().saturating_sub(2);
        let body = String::from_utf8_lossy(&data[8..body_end])
            .trim_end_matches('\0')
            .to_string();
        Ok((id, ptype, body))
    }
}

/// One-shot convenience helper: connect strictly to `127.0.0.1:<port>`, authenticate, and run `cmd`.
pub async fn send_localhost_rcon(port: u16, password: &str, cmd: &str) -> Result<String> {
    let mut client = RconClient::connect_localhost(port, password).await?;
    client.send_command(cmd).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener as AsyncTcpListener;

    async fn write_srv_packet(
        stream: &mut TcpStream,
        id: i32,
        ptype: i32,
        body: &str,
    ) {
        let payload = body.as_bytes();
        let len = (4 + 4 + payload.len() + 2) as i32;
        let mut buf = Vec::new();
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&id.to_le_bytes());
        buf.extend_from_slice(&ptype.to_le_bytes());
        buf.extend_from_slice(payload);
        buf.extend_from_slice(&[0u8, 0u8]);
        stream.write_all(&buf).await.unwrap();
    }

    async fn read_srv_packet(stream: &mut TcpStream) -> (i32, i32, String) {
        let mut lb = [0u8; 4];
        stream.read_exact(&mut lb).await.unwrap();
        let len = i32::from_le_bytes(lb) as usize;
        let mut buf = vec![0u8; len];
        stream.read_exact(&mut buf).await.unwrap();
        let id = i32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        let pt = i32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
        let body = String::from_utf8_lossy(&buf[8..len - 2]).to_string();
        (id, pt, body)
    }

    #[tokio::test]
    async fn localhost_rcon_authenticates_and_executes_reload() {
        let listener = AsyncTcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let secret = generate_session_rcon_password();
        let expected_secret = secret.clone();

        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (id, pt, pass) = read_srv_packet(&mut sock).await;
            assert_eq!(pt, SERVERDATA_AUTH);
            if pass == expected_secret {
                write_srv_packet(&mut sock, id, SERVERDATA_AUTH_RESPONSE, "").await;
                let (cid, cpt, cmd) = read_srv_packet(&mut sock).await;
                assert_eq!(cpt, SERVERDATA_EXECCOMMAND);
                write_srv_packet(
                    &mut sock,
                    cid,
                    SERVERDATA_RESPONSE_VALUE,
                    &format!("Executed: {cmd}"),
                )
                .await;
            } else {
                write_srv_packet(&mut sock, -1, SERVERDATA_AUTH_RESPONSE, "").await;
            }
        });

        let out = send_localhost_rcon(port, &secret, "/reload").await.unwrap();
        assert_eq!(out, "Executed: reload");
        srv.await.unwrap();
    }
}
