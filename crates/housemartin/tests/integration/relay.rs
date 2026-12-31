//! A relay lets a test pause one real request, or lose a real server answer.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

use clickhouse::Client;

use crate::server;

const TIMEOUT: Duration = Duration::from_secs(10);

pub(super) fn serve(
    listener: TcpListener,
    mut intercept: impl FnMut(&[u8], Option<&mut Vec<u8>>) -> io::Result<()>,
) -> io::Result<()> {
    let timeout = Some(TIMEOUT);
    loop {
        let (mut client, _) = listener.accept()?;
        client.set_read_timeout(timeout)?;
        let mut reader = BufReader::new(&client);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            if reader.read_line(&mut headers)? == 0 {
                return Ok(());
            }
        }
        let size = headers.lines().find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length: ")?
                .parse()
                .ok()
        });
        let mut body = Vec::new();
        if let Some(size) = size {
            body.resize(size, 0);
            reader.read_exact(&mut body)?;
        } else {
            // The client sends an insert in chunks. Forward each with its original length.
            loop {
                let mut line = String::new();
                reader.read_line(&mut line)?;
                let size = usize::from_str_radix(line.trim(), 16).map_err(io::Error::other)?;
                body.extend_from_slice(line.as_bytes());
                let start = body.len();
                body.resize(start + size + 2, 0);
                reader.read_exact(&mut body[start..])?;
                if size == 0 {
                    break;
                }
            }
        }
        intercept(&body, None)?;
        // The reply is read to its end, so the server must close the connection after it. The
        // client of the command line does not ask for that.
        if !headers.to_ascii_lowercase().contains("\r\nconnection:") {
            headers.insert_str(headers.len() - 2, "Connection: close\r\n");
        }
        let mut upstream = TcpStream::connect(server::address())?;
        upstream.set_read_timeout(timeout)?;
        upstream.write_all(headers.as_bytes())?;
        upstream.write_all(&body)?;
        let mut reply = Vec::new();
        upstream.read_to_end(&mut reply)?;
        intercept(&body, Some(&mut reply))?;
        client.write_all(&reply)?;
    }
}

pub(super) enum Pause {
    Before(fn(&str) -> bool),
    BeforeThenLose(fn(&str) -> bool, fn(&str) -> bool),
    After(fn(&str) -> bool),
    LoseAnswer(fn(&str) -> bool),
    LoseEveryAnswer(fn(&str) -> bool),
}

impl Pause {
    /// Only the first matching request stops. A missing request fails the test after a bounded wait.
    pub(super) async fn during<R>(
        self,
        run: impl AsyncFnOnce(Client) -> R,
        inspect: impl AsyncFnOnce(),
    ) -> R {
        let through_relay = async |address: String| {
            let client = server::client()
                .with_url(address)
                .with_header("Connection", "close");
            run(client).await
        };
        self.during_at(through_relay, inspect).await
    }

    /// [`Pause::during`] for a run that takes the address of the relay, as the command line does.
    pub(super) async fn during_at<R>(
        self,
        run: impl AsyncFnOnce(String) -> R,
        inspect: impl AsyncFnOnce(),
    ) -> R {
        let listener = TcpListener::bind("127.0.0.1:0")
            .unwrap_or_else(|error| panic!("the relay needs a free port: {error:?}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|error| panic!("the relay has an address: {error:?}"));
        let (arrived, paused) = mpsc::channel();
        let (resume, resumed) = mpsc::channel();
        let task = std::thread::spawn(move || {
            let mut waiting = true;
            serve(listener, |body, reply| {
                let sql = String::from_utf8_lossy(body);
                if waiting {
                    match (&self, reply) {
                        (Self::Before(matches) | Self::BeforeThenLose(matches, _), None)
                            if matches(&sql) => {}
                        (Self::After(matches), Some(_)) if matches(&sql) => {}
                        (
                            Self::LoseAnswer(matches) | Self::LoseEveryAnswer(matches),
                            Some(answer),
                        ) if matches(&sql) => answer.clear(),
                        _ => return Ok(()),
                    }
                    waiting = false;
                    arrived.send(()).map_err(io::Error::other)?;
                    resumed.recv_timeout(TIMEOUT).map_err(io::Error::other)?;
                } else if let (
                    Self::BeforeThenLose(_, lose) | Self::LoseEveryAnswer(lose),
                    Some(answer),
                ) = (&self, reply)
                    && lose(&sql)
                {
                    answer.clear();
                }
                Ok(())
            })
        });
        let check = async {
            tokio::task::spawn_blocking(move || paused.recv_timeout(TIMEOUT))
                .await
                .unwrap_or_else(|error| panic!("the wait finished: {error:?}"))
                .unwrap_or_else(|error| panic!("the request reached the relay: {error:?}"));
            inspect().await;
            resume
                .send(())
                .unwrap_or_else(|error| panic!("the relay is waiting: {error:?}"));
        };
        let (result, ()) = tokio::join!(run(format!("http://{address}")), check);
        drop(
            TcpStream::connect(address)
                .unwrap_or_else(|error| panic!("an empty connection ends the relay: {error:?}")),
        );
        task.join()
            .unwrap_or_else(|error| panic!("the relay ran: {error:?}"))
            .unwrap_or_else(|error| panic!("requests reached the server: {error:?}"));
        result
    }
}
