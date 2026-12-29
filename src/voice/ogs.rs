//! OpenGolfSim's results, for the voice.
//!
//! Shots reach OpenGolfSim through its OpenConnect plugin, which answers
//! with nothing but "shot received". OpenGolfSim's own Developer API (plain
//! TCP, port 3111, JSON) sends a `result` event to every connection when a
//! shot has finished: carry, total, roll, height and lateral, in metres.
//! This task only listens there — it never sends a byte — so the voice can
//! start when the ball has stopped and read the distances on the screen.
//!
//! Source: OpenGolfSim's public help pages (Developer API). Not stated
//! there and assumed here: `lateral` is positive to the right.

use super::phrases::SimResult;
use crate::open_connect::JsonObjectFramer;
use crate::state::{SharedContext, SimulatorPhase};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

/// The Developer API's port.
pub const RESULTS_PORT: u16 = 3111;
const RETRY_EVERY: Duration = Duration::from_secs(4);
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1500);
const CHECK_EVERY: Duration = Duration::from_secs(1);
/// `lateral` as OpenGolfSim sends it: positive is right of the target line.
const LATERAL_POSITIVE_IS_RIGHT: bool = true;

/// The `result` event of one finished shot; `None` for every other message.
pub fn parse_result(text: &str) -> Option<SimResult> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    if value.get("type")?.as_str()? != "result" {
        return None;
    }
    let result = value.pointer("/data/result")?;
    let number = |key: &str| {
        result
            .get(key)
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
    };
    Some(SimResult {
        carry_m: number("carry"),
        total_m: number("total"),
        lateral_m: number("lateral").map(|v| if LATERAL_POSITIVE_IS_RIGHT { v } else { -v }),
        height_m: number("height"),
    })
}

/// Where to listen, while there is a reason to: the voice is on and an
/// OpenConnect simulator is connected. The host is the simulator's own.
fn wanted_host(ctx: &SharedContext) -> Option<String> {
    ctx.read_ui(|ui| {
        let wanted = ui.settings.voice.enabled
            && ui.simulator_link.phase == SimulatorPhase::Connected
            && !ui.pureplay_simulator_active();
        if !wanted {
            return None;
        }
        ui.simulator.as_ref().map(|target| target.addr.clone())
    })
    .filter(|host| !host.is_empty())
}

/// Runs for the life of the app.
pub async fn run(ctx: SharedContext) {
    let mut announced_missing = false;
    loop {
        let Some(host) = wanted_host(&ctx) else {
            announced_missing = false;
            tokio::time::sleep(CHECK_EVERY).await;
            continue;
        };
        let connect = TcpStream::connect((host.as_str(), RESULTS_PORT));
        match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
            Ok(Ok(stream)) => {
                announced_missing = false;
                ctx.logger.info(format!(
                    "Voice: listening for OpenGolfSim results on port {RESULTS_PORT}"
                ));
                ctx.voice.set_results_live(true);
                listen(&ctx, stream, &host).await;
                ctx.voice.set_results_live(false);
                ctx.logger
                    .info("Voice: the OpenGolfSim results connection ended");
            }
            _ => {
                if !announced_missing {
                    announced_missing = true;
                    ctx.logger.debug(format!(
                        "Voice: no OpenGolfSim results on port {RESULTS_PORT}; \
                         shots are read from the app's own numbers"
                    ));
                }
            }
        }
        tokio::time::sleep(RETRY_EVERY).await;
    }
}

/// Read events until the connection ends or there is no reason to listen.
async fn listen(ctx: &SharedContext, mut stream: TcpStream, host: &str) {
    let mut framer = JsonObjectFramer::new();
    let mut buf = [0u8; 4096];
    loop {
        match tokio::time::timeout(CHECK_EVERY, stream.read(&mut buf)).await {
            Err(_) => {
                if wanted_host(ctx).as_deref() != Some(host) {
                    return;
                }
            }
            Ok(Ok(0)) | Ok(Err(_)) => return,
            Ok(Ok(n)) => {
                for object in framer.push(&buf[..n]) {
                    if let Some(result) = parse_result(&object) {
                        ctx.logger.debug(format!(
                            "Voice: OpenGolfSim result carry {:?} m, total {:?} m",
                            result.carry_m, result.total_m
                        ));
                        ctx.voice.sim_result(result);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_documented_result_event_is_read_in_metres() {
        let text = r#"{"type":"result","data":{"result":{"carry":196.06776428222656,
            "height":18.728025436401367,"roll":6.482479572296143,"total":202.54876708984375,
            "lateral":-0.07558325678110123},"club":{"name":"5W","id":"5W","distance":205},
            "shot":{"ballSpeed":135,"verticalLaunchAngle":11.1,"horizontalLaunchAngle":1.2,
            "spinAxis":-2.5,"spinSpeed":4800},"sessionId":22}}"#;
        let result = parse_result(text).expect("a result");
        assert_eq!(result.carry_m, Some(196.06776428222656));
        assert_eq!(result.total_m, Some(202.54876708984375));
        assert_eq!(result.height_m, Some(18.728025436401367));
        assert_eq!(result.lateral_m, Some(-0.07558325678110123));
    }

    #[test]
    fn other_messages_are_not_results() {
        assert!(parse_result(r#"{"type":"player","data":{"club":{"id":"3W"}}}"#).is_none());
        assert!(parse_result(r#"{"type":"result"}"#).is_none());
        assert!(parse_result("not json").is_none());
        // A result without a value leaves that value out.
        let partial = parse_result(r#"{"type":"result","data":{"result":{"carry":100}}}"#).unwrap();
        assert_eq!(partial.carry_m, Some(100.0));
        assert_eq!(partial.total_m, None);
    }

    #[tokio::test]
    async fn a_result_sent_by_the_simulator_reaches_the_voice() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let guard = crate::testdirs::TempDirGuard::new("voice-ogs");
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let ctx = SharedContext::new_in_dir(guard.path().to_path_buf(), tx);
        let events = ctx.voice.capture_for_test();
        let server = tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let (mut socket, _) = listener.accept().await.unwrap();
            // Two events in one write, split mid-object across two writes.
            let text = concat!(
                r#"{"type":"player","data":{}}"#,
                "\n",
                r#"{"type":"result","data":{"result":{"carry":120.5,"total":130.25}}}"#,
                "\n"
            );
            let (a, b) = text.split_at(40);
            socket.write_all(a.as_bytes()).await.unwrap();
            socket.flush().await.unwrap();
            tokio::time::sleep(Duration::from_millis(30)).await;
            socket.write_all(b.as_bytes()).await.unwrap();
        });
        let stream = TcpStream::connect(addr).await.unwrap();
        listen(&ctx, stream, "elsewhere").await;
        server.await.unwrap();
        let got: Vec<_> = events.try_iter().collect();
        assert_eq!(got.len(), 1, "{got:?}");
        match &got[0] {
            crate::voice::Event::Result(result) => {
                assert_eq!(result.carry_m, Some(120.5));
                assert_eq!(result.total_m, Some(130.25));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}
