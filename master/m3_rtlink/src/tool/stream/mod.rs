pub mod engine;
pub mod spec;
pub mod waveform;

pub use engine::{StreamConfig, execute_stream};
pub use spec::{MemTargetSpec, RttSelector, RxSpec, TxSpec};
pub use waveform::SignalSource;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prefixless_and_explicit_txpdo_rxpdo_specs() {
        let auto_sym = RxSpec::parse("iq@2000", 1000.0).unwrap();
        assert!(
            matches!(auto_sym, RxSpec::Auto { ref name, ref raw_target, hz } if name == "iq" && raw_target == "iq" && (hz - 2000.0).abs() < 1e-6)
        );

        let rx_hss = RxSpec::parse("hss:iq@2000", 1000.0).unwrap();
        assert!(
            matches!(rx_hss, RxSpec::Hss { ref name, hz, .. } if name == "iq" && (hz - 2000.0).abs() < 1e-6)
        );

        let rx_addr = RxSpec::parse("hss:vbus=0x20000108:f32@50", 1000.0).unwrap();
        assert!(matches!(
            rx_addr,
            RxSpec::Hss {
                ref name,
                target: MemTargetSpec::Address { address: 0x2000_0108, .. },
                hz
            } if name == "vbus" && (hz - 50.0).abs() < 1e-6
        ));

        let rx_rtt = RxSpec::parse("rtt:1:id,iq@1000", 1000.0).unwrap();
        assert!(
            matches!(rx_rtt, RxSpec::Rtt { channel: RttSelector::Index(1), ref names, .. } if names == &["id", "iq"])
        );

        let rx_pdo = RxSpec::parse("pdo:pos=0x6064:0x00:i32@1000", 100.0).unwrap();
        assert!(
            matches!(rx_pdo, RxSpec::BusPdo { ref name, index: 0x6064, subindex: 0, hz, .. } if name == "pos" && (hz - 1000.0).abs() < 1e-6)
        );

        let tx_auto = TxSpec::parse("g_iq_ref=live(0)", 500.0).unwrap();
        assert_eq!(tx_auto.name(), "tx_g_iq_ref");
        assert_eq!(tx_auto.mode_str(), "auto");
        assert!((tx_auto.hz() - 500.0).abs() < 1e-6);

        let tx_mem = TxSpec::parse("mem:g_iq_ref@500=sine(0,2.5,10)", 100.0).unwrap();
        assert_eq!(tx_mem.name(), "tx_g_iq_ref");
        assert_eq!(tx_mem.mode_str(), "mem");
        assert!((tx_mem.hz() - 500.0).abs() < 1e-6);
        assert!((tx_mem.signal().eval(0.025, None) - 2.5).abs() < 1e-6);

        let tx_rtt = TxSpec::parse("rtt:0:cmd:f32@200=step(0,1.5,500)", 100.0).unwrap();
        assert_eq!(tx_rtt.mode_str(), "rtt");
        assert!((tx_rtt.signal().eval(0.2, None) - 0.0).abs() < 1e-6);
        assert!((tx_rtt.signal().eval(0.6, None) - 1.5).abs() < 1e-6);
    }

    #[test]
    fn parses_dmr_rx_spec_alongside_hss() {
        let rx_dmr = RxSpec::parse("dmr:cd@500", 1000.0).unwrap();
        assert!(
            matches!(rx_dmr, RxSpec::Dmr { ref name, hz, .. } if name == "cd" && (hz - 500.0).abs() < 1e-6)
        );

        let rx_addr = RxSpec::parse("dmr:cd=0x20000200:u16@100", 1000.0).unwrap();
        assert!(matches!(
            rx_addr,
            RxSpec::Dmr {
                ref name,
                target: MemTargetSpec::Address { address: 0x2000_0200, .. },
                hz
            } if name == "cd" && (hz - 100.0).abs() < 1e-6
        ));

        let from_json = RxSpec::from_json(
            &serde_json::json!({"mode": "dmr", "symbol": "iq", "hz": 200.0}),
            1000.0,
        )
        .unwrap();
        assert!(
            matches!(from_json, RxSpec::Dmr { ref name, hz, .. } if name == "iq" && (hz - 200.0).abs() < 1e-6)
        );

        assert!(RxSpec::parse("poll:iq@500", 1000.0).is_err());
    }
}
