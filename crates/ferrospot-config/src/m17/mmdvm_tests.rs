//! M17 on an MMDVM modem (#838): [`super::mmdvm`].

use super::*;
use crate::render::{Runtime, render_all};

const EXAMPLE: &str = include_str!("../../../../examples/m17-mmdvm.toml");
const MMDVM_EXAMPLE: &str = include_str!("../../../../examples/ferrospot.toml");

fn rt() -> Runtime {
    let mut rt = Runtime::new("test-internal-password");
    rt.m17_mqtt_password = "test-m17-password".into();
    rt
}

fn example() -> Config {
    crate::load_toml(EXAMPLE).expect("the M17-on-MMDVM example is valid")
}

fn errors(config: &Config) -> Vec<(String, String)> {
    crate::validate(config)
        .into_iter()
        .map(|e| (e.path, e.message))
        .collect()
}

fn names(config: &Config) -> Vec<&'static str> {
    render_all(config, &rt())
        .unwrap()
        .iter()
        .map(|f| f.name)
        .collect()
}

#[test]
fn the_example_renders_m17_gateway_for_the_mmdvm_modem() {
    let config = example();
    assert!(mmdvm::on_mmdvm(&config));
    let ini = m17_gateway_ini(&config, &rt()).unwrap().unwrap();
    crate::golden::check(
        crate::golden::file("tests/golden/m17-gateway-mmdvm.ini"),
        &ini,
    );
    assert!(ini.contains(
        "[Modem]\nType=mmdvm\nProtocol=uart\nPort=/dev/ttyAMA0\nSpeed=115200\n\
         RXInvert=false\nTXInvert=true\nPTTInvert=false\nTXDelay=100\nRXLevel=50\n\
         TXLevel=50\nRFLevel=100\n"
    ));
    assert!(ini.contains(
        "[Radio]\nRXFrequency=433450000\nTXFrequency=433450000\nFrequencyCorr=0\nDuplex=false\n"
    ));
}

#[test]
fn one_program_owns_the_modem() {
    // M17 on: m17-gateway only. MMDVM-Host and every gateway idle.
    let config = example();
    assert_eq!(modem_owner(&config), "m17-gateway");
    assert_eq!(names(&config), [M17_GATEWAY_INI]);
    // M17 off, DMR and YSF on: MMDVM-Host again, and no m17-gateway.
    let mmdvm = crate::load_toml(MMDVM_EXAMPLE).unwrap();
    assert_eq!(modem_owner(&mmdvm), "mmdvm-host");
    let got = names(&mmdvm);
    assert!(got.contains(&"MMDVM-Host.ini"), "{got:?}");
    assert!(!got.contains(&M17_GATEWAY_INI), "{got:?}");
}

#[test]
fn the_sections_need_a_serial_modem() {
    // Only an MMDVM modem has offsets and a port; any other radio gets the
    // frequencies as they are and no [Modem] section from here.
    let mut sx = crate::load_toml(include_str!("../../../../examples/sx1255.toml")).unwrap();
    sx.rf.rx_frequency_hz = 433_450_000;
    sx.rf.tx_frequency_hz = 433_450_000;
    let mut ini = Ini::new();
    mmdvm::radio_section(&sx, &mut ini);
    mmdvm::modem_section(&sx, &mut ini);
    let text = ini.render().unwrap();
    assert!(text.contains("RXFrequency=433450000\n"), "{text}");
    assert!(!text.contains("[Modem]"), "{text}");
}

#[test]
fn the_calibration_offsets_go_into_the_frequencies() {
    let text = EXAMPLE.replace(
        "speed = 115200\n",
        "speed = 115200\nrx_offset_hz = -250\ntx_offset_hz = 300\n",
    );
    let ini = m17_gateway_ini(&crate::load_toml(&text).unwrap(), &rt())
        .unwrap()
        .unwrap();
    // m17-gateway requires FrequencyCorr; 0, as the offsets are already in.
    assert!(ini.contains("RXFrequency=433449750\nTXFrequency=433450300\nFrequencyCorr=0\n"));
}

#[test]
fn duplex_is_passed_on() {
    let text = EXAMPLE
        .replace("duplex = false", "duplex = true")
        .replace("tx_frequency_hz = 433450000", "tx_frequency_hz = 438450000");
    let ini = m17_gateway_ini(&crate::load_toml(&text).unwrap(), &rt())
        .unwrap()
        .unwrap();
    assert!(ini.contains("TXFrequency=438450000\nFrequencyCorr=0\nDuplex=true\n"));
}

#[test]
fn m17_runs_alone_on_an_mmdvm_modem() {
    let mut config = example();
    config.dmr.enabled = true;
    config.ysf.enabled = true;
    config.dstar.enabled = true;
    let got = errors(&config);
    for path in ["dmr.enabled", "ysf.enabled", "dstar.enabled"] {
        let (_, message) = got
            .iter()
            .find(|(p, _)| p == path)
            .unwrap_or_else(|| panic!("{path} in {got:?}"));
        assert!(message.contains("runs on its own"), "{message}");
    }
    assert!(!got.iter().any(|(p, _)| p == "m17.enabled"), "{got:?}");
}

#[test]
fn the_band_check_must_apply() {
    let mut config = example();
    config.rf.region = None;
    let got = errors(&config);
    assert!(got.iter().any(|(p, _)| p == "rf.region"), "{got:?}");
    // MMDVM-Host on the same modem still only gets the warning (NFR-12).
    let mut mmdvm = crate::load_toml(MMDVM_EXAMPLE).unwrap();
    mmdvm.rf.region = None;
    assert!(!errors(&mmdvm).iter().any(|(p, _)| p == "rf.region"));
}

#[test]
fn what_m17_gateway_or_the_firmware_would_refuse_is_refused() {
    let speed = EXAMPLE.replace("speed = 115200", "speed = 100000");
    let sat = EXAMPLE.replace("433450000", "436500000");
    let nextion = format!("{EXAMPLE}\n[display]\ntype = \"nextion\"\n");
    for (text, path) in [
        (speed, "modem.speed"),
        (sat.clone(), "rf.rx_frequency_hz"),
        (sat, "rf.tx_frequency_hz"),
        (nextion, "display.port"),
    ] {
        match crate::load_toml(&text) {
            Err(crate::LoadError::Invalid(e)) => {
                assert!(e.iter().any(|e| e.path == path), "{path}: {e:?}");
            }
            other => panic!("{path} must be refused: {other:?}"),
        }
    }
    // A Nextion on its own port still works.
    let own = format!("{EXAMPLE}\n[display]\ntype = \"nextion\"\nport = \"/dev/ttyUSB0\"\n");
    assert!(crate::load_toml(&own).is_ok());
}

#[test]
fn the_offsets_count_for_the_satellite_segment() {
    // 434.9999 MHz plus 200 Hz lands in 435-438 MHz.
    let text = EXAMPLE.replace("433450000", "434999900").replace(
        "speed = 115200\n",
        "speed = 115200\nrx_offset_hz = 200\ntx_offset_hz = 200\n",
    );
    match crate::load_toml(&text) {
        Err(crate::LoadError::Invalid(e)) => {
            assert!(e.iter().any(|e| e.path == "rf.tx_frequency_hz"), "{e:?}");
        }
        other => panic!("the tuned frequency must be checked: {other:?}"),
    }
}

#[test]
fn m17_needs_a_radio() {
    let text = EXAMPLE.replace(
        "kind = \"serial\"\nport = \"/dev/ttyAMA0\"\nspeed = 115200",
        "kind = \"null\"",
    );
    match crate::load_toml(&text) {
        Err(crate::LoadError::Invalid(e)) => {
            assert!(e.iter().any(|e| e.path == "m17.enabled"), "{e:?}");
        }
        other => panic!("M17 without a radio must be refused: {other:?}"),
    }
}

#[test]
fn cw_id_warnings_follow_the_owner() {
    let mut config = example();
    let cw = |c: &Config| {
        crate::warnings(c)
            .into_iter()
            .filter(|w| w.path == "station.cw_id.enabled")
            .map(|w| w.message)
            .collect::<Vec<_>>()
    };
    // Off: no "turn CW ID on", since MMDVM-Host couldn't send it.
    assert_eq!(cw(&config), Vec::<String>::new());
    config.station.cw_id.enabled = true;
    let got = cw(&config);
    assert_eq!(got.len(), 1);
    assert!(
        got[0].contains("No CW ID is sent while M17 is on"),
        "{got:?}"
    );
}
