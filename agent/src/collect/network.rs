use crate::config::{Config, Settings, Wake};
use crate::hub::Hub;
use crate::server::is_local;
use crate::wait;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ureq::Agent;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
    GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, ICMP_ECHO_REPLY, IF_TYPE_ETHERNET_CSMACD,
    IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces,
    WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, wlan_intf_opcode_current_connection,
};
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS};

const DEFAULT_TARGETS: [&str; 2] = ["1.1.1.1", "8.8.8.8"];
const MOST_TARGETS: usize = 8;
const SAMPLES: usize = 60;
const WEB_EVERY: Duration = Duration::from_secs(30);
const PATIENCE: Duration = Duration::from_millis(1_500);
const FORGET_AFTER: Duration = Duration::from_secs(90);

struct Series {
    samples: VecDeque<Option<u32>>,
    code: Option<u16>,
    public: bool,
    at: Instant,
    pending: Option<JoinHandle<Probe>>,
}

struct Probe {
    ms: Option<u32>,
    code: Option<u16>,
    public: bool,
}

struct Adapter {
    id: String,
    name: String,
    wifi: bool,
    mbps: u64,
    ip: Ipv4Addr,
    prefix: u8,
    mac: Option<[u8; 6]>,
    gateway: Option<Ipv4Addr>,
    metric: u32,
}

pub struct Network {
    config: Arc<Config>,
    history: Mutex<HashMap<String, Series>>,
}

impl Network {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            history: Mutex::default(),
        }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("network", Duration::from_secs(5), || {
            Some(state(
                &mut self.history.lock().unwrap(),
                &self.targets(),
                &self.config.read(|settings| settings.wake.clone()),
            ))
        })
    }

    fn targets(&self) -> Vec<String> {
        self.config.read(watched)
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        let text = |key: &str| {
            message[key]
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| format!("{action} needs {key}"))
        };
        let said = match action {
            "network.add" => {
                let target = text("target")?;
                let targets = added(self.targets(), target)?;
                self.save(|settings| settings.targets = Some(targets))?;
                format!("Now watching {target}")
            }
            "network.remove" => {
                let target = text("target")?;
                let mut targets = self.targets();
                let before = targets.len();
                targets.retain(|known| known != target);
                if targets.len() == before {
                    return Err(format!("{target} is not being watched"));
                }
                self.save(|settings| settings.targets = Some(targets))?;
                format!("Stopped watching {target}")
            }
            "network.wake" => {
                let mac = parse_mac(text("mac")?)?;
                wake(mac, &routes())?;
                let shown = show_mac(mac);
                let name = self.config.read(|settings| {
                    settings
                        .wake
                        .iter()
                        .find(|device| device.mac == shown)
                        .map(|device| device.name.clone())
                });
                format!("Sent the wake signal to {}", name.unwrap_or(shown))
            }
            "network.save" => {
                let name = text("name")?.chars().take(40).collect::<String>();
                let mac = show_mac(parse_mac(text("mac")?)?);
                let device = Wake {
                    name: name.clone(),
                    mac,
                };
                self.save(|settings| {
                    settings.wake.retain(|known| known.mac != device.mac);
                    settings.wake.push(device);
                })?;
                format!("{name} is saved")
            }
            "network.forget" => {
                let mac = show_mac(parse_mac(text("mac")?)?);
                let name = self
                    .config
                    .read(|settings| {
                        settings
                            .wake
                            .iter()
                            .find(|device| device.mac == mac)
                            .map(|device| device.name.clone())
                    })
                    .ok_or("That device is not saved")?;
                self.save(|settings| settings.wake.retain(|known| known.mac != mac))?;
                format!("{name} is removed")
            }
            other => return Err(format!("unknown network action {other}")),
        };
        Ok(said.into())
    }

    fn save(&self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        self.config
            .update(change)
            .map_err(|error| format!("The PC could not save it: {error}"))
    }
}

pub fn watched(settings: &Settings) -> Vec<String> {
    settings
        .targets
        .clone()
        .unwrap_or_else(|| DEFAULT_TARGETS.map(str::to_owned).to_vec())
}

fn added(mut targets: Vec<String>, target: &str) -> Result<Vec<String>, String> {
    let web = target.starts_with("https://") || target.starts_with("http://");
    let allowed = |letter: char| {
        if web {
            !letter.is_control() && !letter.is_whitespace()
        } else {
            letter.is_ascii_alphanumeric() || letter == '.' || letter == '-'
        }
    };
    if target.len() > 200 || !target.chars().all(allowed) {
        return Err("Type a host name, an IPv4 address or a web address".to_owned());
    }
    if targets
        .iter()
        .any(|known| known.eq_ignore_ascii_case(target))
    {
        return Err(format!("{target} is already being watched"));
    }
    if targets.len() >= MOST_TARGETS {
        return Err(format!("Limit reached ({MOST_TARGETS}). Remove one first"));
    }
    targets.push(target.to_owned());
    Ok(targets)
}

fn state(history: &mut HashMap<String, Series>, targets: &[String], wake: &[Wake]) -> Value {
    history.retain(|target, series| targets.contains(target) && series.at.elapsed() < FORGET_AFTER);
    let link = adapters()
        .into_iter()
        .filter(|adapter| adapter.gateway.is_some())
        .min_by_key(|adapter| adapter.metric);
    collect_answers(history);
    for target in targets {
        let series = series(history, target);
        if series.pending.is_none()
            && (!is_web(target) || series.samples.is_empty() || series.at.elapsed() >= WEB_EVERY)
        {
            let target = target.clone();
            series.at = Instant::now();
            series.pending = Some(std::thread::spawn(move || probe(&target)));
        }
    }
    let router = link.as_ref().and_then(|link| link.gateway).and_then(ping);
    wait::until(PATIENCE, || {
        history
            .iter()
            .filter(|(target, _)| !is_web(target))
            .filter_map(|(_, series)| series.pending.as_ref())
            .all(JoinHandle::is_finished)
    });
    collect_answers(history);
    let reached = targets
        .iter()
        .filter_map(|target| history.get(target))
        .filter(|series| series.public)
        .map(|series| series.samples.back().copied().flatten().is_some())
        .collect::<Vec<_>>();
    json!({
        "online": (!reached.is_empty()).then(|| reached.contains(&true)),
        "link": link.map(|link| {
            let radio = link.wifi.then(|| wireless(&link.id)).flatten();
            json!({
                "kind": if link.wifi { "wifi" } else { "ethernet" },
                "name": radio.as_ref().map_or(link.name.as_str(), |(name, _)| name),
                "signal": radio.as_ref().map(|(_, signal)| *signal),
                "speed": link.mbps,
                "ip": link.ip.to_string(),
                "router": link.gateway.map(|gateway| gateway.to_string()),
                "ms": router,
            })
        }),
        "targets": targets
            .iter()
            .filter_map(|target| {
                let series = history.get(target).filter(|series| !series.samples.is_empty())?;
                Some(summary(target, series))
            })
            .collect::<Vec<_>>(),
        "wake": wake,
    })
}

fn collect_answers(history: &mut HashMap<String, Series>) {
    let answered = history
        .iter_mut()
        .filter_map(|(target, series)| {
            let probe = series.pending.take_if(|probe| probe.is_finished())?;
            Some((target.clone(), probe.join().ok()?))
        })
        .collect::<Vec<_>>();
    for (target, probe) in answered {
        record(history, &target, probe);
    }
}

fn series<'a>(history: &'a mut HashMap<String, Series>, target: &str) -> &'a mut Series {
    history.entry(target.to_owned()).or_insert_with(|| Series {
        samples: VecDeque::new(),
        code: None,
        public: false,
        at: Instant::now(),
        pending: None,
    })
}

fn record(history: &mut HashMap<String, Series>, target: &str, probe: Probe) {
    let series = series(history, target);
    series.samples.push_back(probe.ms);
    if series.samples.len() > SAMPLES {
        series.samples.pop_front();
    }
    series.code = probe.code;
    series.public |= probe.public;
    series.at = Instant::now();
}

fn summary(target: &str, series: &Series) -> Value {
    let answered = series.samples.iter().flatten().collect::<Vec<_>>();
    let lost = series.samples.len() - answered.len();
    json!({
        "name": target,
        "web": is_web(target),
        "ms": series.samples.back().copied().flatten(),
        "avg": (!answered.is_empty())
            .then(|| answered.iter().copied().sum::<u32>() / answered.len() as u32),
        "loss": (lost * 100).checked_div(series.samples.len()),
        "code": series.code,
        "history": series.samples,
    })
}

fn is_web(target: &str) -> bool {
    target.contains("://")
}

fn probe(target: &str) -> Probe {
    if is_web(target) {
        let agent: Agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .http_status_as_error(false)
            .build()
            .into();
        let start = Instant::now();
        let code = agent
            .get(target)
            .call()
            .ok()
            .map(|reply| reply.status().as_u16());
        return Probe {
            ms: code
                .filter(|code| *code < 400)
                .map(|_| start.elapsed().as_millis() as u32),
            code,
            public: false,
        };
    }
    let ip = (target, 0).to_socket_addrs().ok().and_then(|mut found| {
        found.find_map(|address| match address.ip() {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        })
    });
    Probe {
        ms: ip.and_then(ping),
        code: None,
        public: ip.is_some_and(|ip| !is_local(ip.into())),
    }
}

fn ping(ip: Ipv4Addr) -> Option<u32> {
    let mut reply = [0u64; 16];
    let data = *b"slate";
    unsafe {
        let icmp = IcmpCreateFile().ok()?;
        let sent = IcmpSendEcho(
            icmp,
            u32::from_ne_bytes(ip.octets()),
            data.as_ptr().cast(),
            data.len() as u16,
            None,
            reply.as_mut_ptr().cast(),
            size_of_val(&reply) as u32,
            1_000,
        );
        let _ = IcmpCloseHandle(icmp);
        let reply = &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>();
        (sent > 0 && reply.Status == 0).then_some(reply.RoundTripTime)
    }
}

fn ipv4(address: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    unsafe {
        let raw = address.lpSockaddr;
        (!raw.is_null() && (*raw).sa_family == AF_INET).then(|| {
            Ipv4Addr::from(
                (*raw.cast::<SOCKADDR_IN>())
                    .sin_addr
                    .S_un
                    .S_addr
                    .to_ne_bytes(),
            )
        })
    }
}

fn adapters() -> Vec<Adapter> {
    let mut size = 32 * 1024u32;
    let mut buffer = Vec::<u64>::new();
    let mut status = 111;
    while status == 111 {
        buffer.resize(size as usize / 8 + 1, 0);
        status = unsafe {
            GetAdaptersAddresses(
                AF_INET.0.into(),
                GAA_FLAG_INCLUDE_GATEWAYS
                    | GAA_FLAG_SKIP_ANYCAST
                    | GAA_FLAG_SKIP_MULTICAST
                    | GAA_FLAG_SKIP_DNS_SERVER,
                None,
                Some(buffer.as_mut_ptr().cast()),
                &mut size,
            )
        };
    }
    let mut found = Vec::new();
    if status != 0 {
        return found;
    }
    let mut at = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !at.is_null() {
        let entry = unsafe { &*at };
        at = entry.Next;
        let wired = entry.IfType == IF_TYPE_ETHERNET_CSMACD;
        let wifi = entry.IfType == IF_TYPE_IEEE80211;
        let unicast = unsafe { entry.FirstUnicastAddress.as_ref() };
        let Some((unicast, ip)) =
            unicast.and_then(|unicast| Some((unicast, ipv4(&unicast.Address)?)))
        else {
            continue;
        };
        if entry.OperStatus != IfOperStatusUp || !(wired || wifi) {
            continue;
        }
        found.push(Adapter {
            id: unsafe { entry.AdapterName.to_string() }.unwrap_or_default(),
            name: unsafe { entry.FriendlyName.to_string() }.unwrap_or_default(),
            wifi,
            mbps: entry.TransmitLinkSpeed / 1_000_000,
            ip,
            mac: entry.PhysicalAddress[..6]
                .try_into()
                .ok()
                .filter(|_| entry.PhysicalAddressLength == 6),
            prefix: unicast.OnLinkPrefixLength,
            gateway: unsafe { entry.FirstGatewayAddress.as_ref() }
                .and_then(|gateway| ipv4(&gateway.Address)),
            metric: entry.Ipv4Metric,
        });
    }
    found
}

fn wireless(adapter: &str) -> Option<(String, u32)> {
    unsafe {
        let mut client = HANDLE::default();
        let mut version = 0;
        if WlanOpenHandle(2, None, &mut version, &mut client) != 0 {
            return None;
        }
        let mut list = std::ptr::null_mut::<WLAN_INTERFACE_INFO_LIST>();
        let mut found = None;
        if WlanEnumInterfaces(client, None, &mut list) == 0 {
            let interfaces = std::slice::from_raw_parts(
                (*list).InterfaceInfo.as_ptr(),
                (*list).dwNumberOfItems as usize,
            );
            if let Some(interface) = interfaces.iter().find(|interface| {
                format!("{{{:?}}}", interface.InterfaceGuid).eq_ignore_ascii_case(adapter)
            }) {
                let mut size = 0;
                let mut data = std::ptr::null_mut();
                if WlanQueryInterface(
                    client,
                    &interface.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut size,
                    &mut data,
                    None,
                ) == 0
                {
                    let about =
                        &(*data.cast::<WLAN_CONNECTION_ATTRIBUTES>()).wlanAssociationAttributes;
                    let ssid = &about.dot11Ssid;
                    found = Some((
                        String::from_utf8_lossy(&ssid.ucSSID[..ssid.uSSIDLength as usize])
                            .into_owned(),
                        about.wlanSignalQuality,
                    ));
                    WlanFreeMemory(data);
                }
            }
            WlanFreeMemory(list.cast());
        }
        WlanCloseHandle(client, None);
        found
    }
}

fn parse_mac(text: &str) -> Result<[u8; 6], String> {
    let digits = text
        .chars()
        .filter(|letter| !matches!(letter, ':' | '-' | '.' | ' '))
        .collect::<String>();
    Some(&digits)
        .filter(|digits| digits.len() == 12 && digits.chars().all(|d| d.is_ascii_hexdigit()))
        .and_then(|digits| u64::from_str_radix(digits, 16).ok())
        .filter(|number| *number != 0 && *number != 0xffff_ffff_ffff)
        .and_then(|number| number.to_be_bytes()[2..].try_into().ok())
        .ok_or_else(|| "A MAC address looks like AA:BB:CC:DD:EE:FF".to_owned())
}

fn show_mac(mac: [u8; 6]) -> String {
    mac.map(|byte| format!("{byte:02X}")).join(":")
}

fn broadcast(ip: Ipv4Addr, prefix: u8) -> Ipv4Addr {
    Ipv4Addr::from(u32::from(ip) | u32::MAX.checked_shr(prefix.into()).unwrap_or(0))
}

fn at_home() -> Vec<Adapter> {
    let mut adapters = adapters();
    adapters.retain(|adapter| adapter.ip.is_private() && adapter.gateway.is_some());
    adapters.sort_by_key(|adapter| (adapter.wifi, adapter.metric));
    adapters
}

pub fn addresses() -> Vec<Ipv4Addr> {
    at_home().iter().map(|adapter| adapter.ip).collect()
}

pub fn macs() -> Vec<String> {
    at_home()
        .iter()
        .filter_map(|adapter| adapter.mac.map(show_mac))
        .take(4)
        .collect()
}

fn routes() -> Vec<(Ipv4Addr, SocketAddr)> {
    adapters()
        .iter()
        .filter(|adapter| adapter.ip.is_private() && adapter.prefix < 31)
        .flat_map(|adapter| {
            [broadcast(adapter.ip, adapter.prefix), Ipv4Addr::BROADCAST]
                .map(|to| (adapter.ip, SocketAddrV4::new(to, 9).into()))
        })
        .collect()
}

fn wake(mac: [u8; 6], routes: &[(Ipv4Addr, SocketAddr)]) -> Result<(), String> {
    let mut packet = vec![0xff; 6];
    packet.extend(mac.repeat(16));
    let mut sent = false;
    let mut failed = "this PC is not on a home or office network".to_owned();
    for &(from, to) in routes {
        let outcome = UdpSocket::bind((from, 0)).and_then(|socket| {
            socket.set_broadcast(true)?;
            socket.send_to(&packet, to)
        });
        match outcome {
            Ok(_) => sent = true,
            Err(error) => failed = error.to_string(),
        }
    }
    sent.then_some(())
        .ok_or_else(|| format!("The wake signal was not sent: {failed}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_is_read_in_any_common_form_and_nonsense_is_refused() {
        for written in [
            "aa:bb:cc:dd:ee:0f",
            "AA-BB-CC-DD-EE-0F",
            "aabb.ccdd.ee0f",
            "aabbccddee0f",
        ] {
            assert_eq!(show_mac(parse_mac(written).unwrap()), "AA:BB:CC:DD:EE:0F");
        }
        for bad in [
            "",
            "aa:bb:cc:dd:ee",
            "gg:bb:cc:dd:ee:ff",
            "00:00:00:00:00:00",
            "ff:ff:ff:ff:ff:ff",
            "+abbccddee0f",
        ] {
            assert!(parse_mac(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_wake_packet_is_six_ones_then_the_address_sixteen_times() {
        let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mac = [1, 2, 3, 4, 5, 6];
        wake(
            mac,
            &[(Ipv4Addr::LOCALHOST, receiver.local_addr().unwrap())],
        )
        .unwrap();
        let mut got = [0; 200];
        let length = receiver.recv(&mut got).unwrap();
        assert_eq!(length, 102);
        assert_eq!(got[..6], [0xff; 6]);
        assert!(got[6..length].chunks(6).all(|part| part == mac));
        assert!(wake(mac, &[]).is_err());
    }

    #[test]
    fn a_subnet_is_woken_through_its_broadcast_address() {
        let ip = Ipv4Addr::new(192, 168, 5, 7);
        assert_eq!(broadcast(ip, 24), Ipv4Addr::new(192, 168, 5, 255));
        assert_eq!(broadcast(ip, 16), Ipv4Addr::new(192, 168, 255, 255));
    }

    #[test]
    fn targets_are_checked_before_they_are_watched() {
        let targets = added(vec!["1.1.1.1".to_owned()], "https://example.com/health").unwrap();
        assert_eq!(targets.len(), 2);
        assert!(added(targets.clone(), "1.1.1.1").is_err());
        assert!(added(targets.clone(), "two words").is_err());
        assert!(added(targets, "host/path").is_err());
        let full = (0..MOST_TARGETS).map(|at| format!("host{at}")).collect();
        assert!(added(full, "one-more").is_err());
    }

    #[test]
    fn a_slow_web_address_does_not_hold_up_the_rest() {
        let server = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let targets = [format!("http://{}", server.local_addr().unwrap())];
        let mut history = HashMap::new();
        let started = Instant::now();
        state(&mut history, &targets, &[]);
        assert!(started.elapsed() < Duration::from_secs(4));
        assert!(history[&targets[0]].pending.is_some());
    }

    #[test]
    fn a_host_name_that_is_looked_up_for_long_does_not_hold_up_the_rest() {
        let targets = ["nas", "127.0.0.1"].map(str::to_owned);
        let mut history = HashMap::new();
        series(&mut history, "nas").pending = Some(std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(8));
            probe("127.0.0.1")
        }));
        let started = Instant::now();
        let state = state(&mut history, &targets, &[]);
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(state["targets"].as_array().unwrap().len(), 1);
        assert_eq!(state["targets"][0]["name"], "127.0.0.1");
        assert!(history["nas"].pending.is_some());
    }

    #[test]
    fn loss_and_average_come_from_the_last_samples_only() {
        let mut history = HashMap::new();
        for ms in std::iter::repeat_n(None, 10)
            .chain(std::iter::repeat_n(Some(10), SAMPLES - 3))
            .chain([Some(10), None, Some(10)])
        {
            record(
                &mut history,
                "a",
                Probe {
                    ms,
                    code: None,
                    public: true,
                },
            );
        }
        let summary = summary("a", &history["a"]);
        assert_eq!(summary["history"].as_array().unwrap().len(), SAMPLES);
        assert_eq!(summary["avg"], 10);
        assert_eq!(summary["loss"], 1);
    }

    #[test]
    #[ignore = "reads this PC's network and pings public addresses"]
    fn show_the_network_state() {
        let mut targets = DEFAULT_TARGETS.map(str::to_owned).to_vec();
        targets.push("https://example.com".to_owned());
        println!("{:#}", state(&mut HashMap::new(), &targets, &[]));
        println!("{:?}", routes().len());
    }
}
