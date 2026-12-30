//! Full Windows Filtering Platform (WFP) User-mode Dynamic Rule Engine.
//!
//! Uses `FWPM_SESSION_FLAG_DYNAMIC` so if `ClassGrid.Service.exe` ever crashes or is uninstalled,
//! Windows Base Filtering Engine (BFE) automatically deletes every ClassGrid filter and never
//! leaves a student PC permanently disconnected from the network.

use std::net::Ipv4Addr;

/// Known public DNS-over-HTTPS (DoH) / public resolver IPv4 endpoints blocked when
/// Domain Filtering is active so browsers cannot bypass `LocalDnsFilterServer`.
pub const KNOWN_DOH_BYPASS_IPS: &[Ipv4Addr] = &[
    Ipv4Addr::new(1, 1, 1, 1),     // Cloudflare
    Ipv4Addr::new(1, 0, 0, 1),     // Cloudflare
    Ipv4Addr::new(8, 8, 8, 8),     // Google Public DNS
    Ipv4Addr::new(8, 8, 4, 4),     // Google Public DNS
    Ipv4Addr::new(9, 9, 9, 9),     // Quad9
    Ipv4Addr::new(149, 112, 112, 112),
    Ipv4Addr::new(208, 67, 222, 222), // OpenDNS
    Ipv4Addr::new(208, 67, 220, 220),
];

/// Standard RFC1918 + Loopback LAN subnets always permitted so Teacher <-> Student
/// Control, File Sync, and Broadcast NEVER break when Internet is blocked.
pub const ALWAYS_PERMIT_LAN_CIDRS: &[(Ipv4Addr, Ipv4Addr)] = &[
    (Ipv4Addr::new(127, 0, 0, 0), Ipv4Addr::new(255, 0, 0, 0)),       // Loopback
    (Ipv4Addr::new(10, 0, 0, 0), Ipv4Addr::new(255, 0, 0, 0)),        // 10.0.0.0/8
    (Ipv4Addr::new(172, 16, 0, 0), Ipv4Addr::new(255, 240, 0, 0)),    // 172.16.0.0/12
    (Ipv4Addr::new(192, 168, 0, 0), Ipv4Addr::new(255, 255, 0, 0)),   // 192.168.0.0/16
    (Ipv4Addr::new(169, 254, 0, 0), Ipv4Addr::new(255, 255, 0, 0)),   // Link-local
    (Ipv4Addr::new(239, 255, 42, 0), Ipv4Addr::new(255, 255, 255, 0)), // ClassGrid Multicast
];

#[cfg(windows)]
pub mod win_wfp {
    use super::{ALWAYS_PERMIT_LAN_CIDRS, KNOWN_DOH_BYPASS_IPS};
    use std::net::Ipv4Addr;
    use windows::core::{GUID, PCWSTR, PWSTR};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::WindowsFilteringPlatform::{
        FwpmEngineClose0, FwpmEngineOpen0, FwpmFilterAdd0, FwpmFilterDeleteById0,
        FwpmSubLayerAdd0, FwpmTransactionAbort0, FwpmTransactionBegin0, FwpmTransactionCommit0,
        FWP_ACTION_BLOCK, FWP_ACTION_PERMIT, FWP_CONDITION_VALUE0, FWP_CONDITION_VALUE0_0,
        FWP_MATCH_EQUAL, FWP_UINT16, FWP_UINT8, FWP_V4_ADDR_AND_MASK, FWP_V4_ADDR_MASK,
        FWP_VALUE0, FWP_VALUE0_0, FWPM_ACTION0, FWPM_CONDITION_IP_REMOTE_ADDRESS,
        FWPM_CONDITION_IP_REMOTE_PORT, FWPM_FILTER0, FWPM_FILTER_CONDITION0,
        FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_SESSION0, FWPM_SESSION_FLAG_DYNAMIC,
        FWPM_SUBLAYER0,
    };

    /// Dedicated ClassGrid WFP Sublayer GUID (isolated from Windows Defender Firewall rules).
    const CLASSGRID_SUBLAYER_GUID: GUID = GUID::from_u128(0xC1A5_6B1D_4E20_4B91_9F01_77AA_0000_0001);

    /// Managed WFP Policy Controller supporting live toggling between:
    /// - Unrestricted
    /// - Block All Internet (while keeping LAN + Multicast Broadcast 100% alive)
    /// - Block External DNS/DoT/DoH bypass (forcing traffic through Local DNS Filter Proxy)
    pub struct WfpPolicyController {
        engine: HANDLE,
        active_filter_ids: Vec<u64>,
    }

    impl WfpPolicyController {
        pub fn open() -> Result<Self, String> {
            unsafe {
                let mut session = FWPM_SESSION0::default();
                session.flags = FWPM_SESSION_FLAG_DYNAMIC;
                let mut engine = HANDLE::default();
                let st = FwpmEngineOpen0(
                    PCWSTR::null(),
                    10, // RPC_C_AUTHN_WINNT
                    None,
                    Some(&session),
                    &mut engine,
                );
                if st != 0 {
                    return Err(format!("FwpmEngineOpen0 failed: {st:#x}"));
                }

                // Register dedicated high-weight Sublayer
                let mut name: Vec<u16> = "ClassGrid Network Policy Sublayer\0".encode_utf16().collect();
                let mut sublayer = FWPM_SUBLAYER0::default();
                sublayer.subLayerKey = CLASSGRID_SUBLAYER_GUID;
                sublayer.displayData.name = PWSTR(name.as_mut_ptr());
                sublayer.weight = 0x7FFF;

                let st_sub = FwpmSubLayerAdd0(engine, &sublayer, None);
                // 0x80320009 = FWP_E_ALREADY_EXISTS (harmless)
                if st_sub != 0 && st_sub != 0x8032_0009 {
                    let _ = FwpmEngineClose0(engine);
                    return Err(format!("FwpmSubLayerAdd0 failed: {st_sub:#x}"));
                }

                Ok(Self {
                    engine,
                    active_filter_ids: Vec::new(),
                })
            }
        }

        /// Atomically replaces all active ClassGrid WFP rules inside a BFE transaction.
        pub fn apply_rules(
            &mut self,
            block_all_internet: bool,
            enforce_local_dns_only: bool,
        ) -> Result<(), String> {
            unsafe {
                let tx = FwpmTransactionBegin0(self.engine, 0);
                if tx != 0 {
                    return Err(format!("FwpmTransactionBegin0 failed: {tx:#x}"));
                }

                // 1. Remove previous dynamic rules
                for id in self.active_filter_ids.drain(..) {
                    let _ = FwpmFilterDeleteById0(self.engine, id);
                }

                let mut new_ids = Vec::new();
                let res = (|| -> Result<(), String> {
                    if block_all_internet || enforce_local_dns_only {
                        // Priority 100 (PERMIT): Always keep LAN + Loopback + ClassGrid Multicast alive
                        for &(addr, mask) in ALWAYS_PERMIT_LAN_CIDRS {
                            let id = self.add_cidr_rule(
                                "ClassGrid Allow LAN",
                                addr,
                                mask,
                                true,
                                100,
                            )?;
                            new_ids.push(id);
                        }
                    }

                    if enforce_local_dns_only && !block_all_internet {
                        // Priority 70 (BLOCK): Prevent bypassing Local DNS Filter via external port 53 / DoT 853
                        for port in [53u16, 853u16] {
                            let id = self.add_remote_port_block("ClassGrid Block External DNS", port, 70)?;
                            new_ids.push(id);
                        }
                        // Priority 70 (BLOCK): Prevent DoH bypass to public DoH resolvers
                        for &doh_ip in KNOWN_DOH_BYPASS_IPS {
                            let id = self.add_cidr_rule(
                                "ClassGrid Block DoH Resolver",
                                doh_ip,
                                Ipv4Addr::new(255, 255, 255, 255),
                                false,
                                70,
                            )?;
                            new_ids.push(id);
                        }
                    }

                    if block_all_internet {
                        // Priority 50 (BLOCK): Block all remaining non-LAN IPv4 outbound traffic
                        let id = self.add_cidr_rule(
                            "ClassGrid Block All Internet",
                            Ipv4Addr::new(0, 0, 0, 0),
                            Ipv4Addr::new(0, 0, 0, 0),
                            false,
                            50,
                        )?;
                        new_ids.push(id);
                    }
                    Ok(())
                })();

                match res {
                    Ok(()) => {
                        let c = FwpmTransactionCommit0(self.engine);
                        if c != 0 {
                            let _ = FwpmTransactionAbort0(self.engine);
                            return Err(format!("FwpmTransactionCommit0 failed: {c:#x}"));
                        }
                        self.active_filter_ids = new_ids;
                        Ok(())
                    }
                    Err(e) => {
                        let _ = FwpmTransactionAbort0(self.engine);
                        Err(e)
                    }
                }
            }
        }

        unsafe fn add_cidr_rule(
            &self,
            label: &str,
            addr: Ipv4Addr,
            mask: Ipv4Addr,
            permit: bool,
            weight: u8,
        ) -> Result<u64, String> {
            let mut title: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let mut v4_mask = FWP_V4_ADDR_AND_MASK {
                addr: u32::from(addr),
                mask: u32::from(mask),
            };

            let mut cond = FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_V4_ADDR_MASK,
                    Anonymous: FWP_CONDITION_VALUE0_0 {
                        v4AddrMask: &mut v4_mask,
                    },
                },
            };

            let mut filter = FWPM_FILTER0::default();
            filter.displayData.name = PWSTR(title.as_mut_ptr());
            filter.layerKey = FWPM_LAYER_ALE_AUTH_CONNECT_V4;
            filter.subLayerKey = CLASSGRID_SUBLAYER_GUID;
            filter.weight = FWP_VALUE0 {
                r#type: FWP_UINT8,
                Anonymous: FWP_VALUE0_0 { uint8: weight },
            };
            filter.action = FWPM_ACTION0 {
                r#type: if permit { FWP_ACTION_PERMIT } else { FWP_ACTION_BLOCK },
                ..Default::default()
            };
            filter.numFilterConditions = 1;
            filter.filterCondition = &mut cond;

            let mut filter_id = 0u64;
            let st = FwpmFilterAdd0(self.engine, &filter, None, Some(&mut filter_id));
            if st != 0 {
                return Err(format!("FwpmFilterAdd0({label}) failed: {st:#x}"));
            }
            Ok(filter_id)
        }

        unsafe fn add_remote_port_block(
            &self,
            label: &str,
            port: u16,
            weight: u8,
        ) -> Result<u64, String> {
            let mut title: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let mut cond = FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_REMOTE_PORT,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint16: port },
                },
            };

            let mut filter = FWPM_FILTER0::default();
            filter.displayData.name = PWSTR(title.as_mut_ptr());
            filter.layerKey = FWPM_LAYER_ALE_AUTH_CONNECT_V4;
            filter.subLayerKey = CLASSGRID_SUBLAYER_GUID;
            filter.weight = FWP_VALUE0 {
                r#type: FWP_UINT8,
                Anonymous: FWP_VALUE0_0 { uint8: weight },
            };
            filter.action = FWPM_ACTION0 {
                r#type: FWP_ACTION_BLOCK,
                ..Default::default()
            };
            filter.numFilterConditions = 1;
            filter.filterCondition = &mut cond;

            let mut filter_id = 0u64;
            let st = FwpmFilterAdd0(self.engine, &filter, None, Some(&mut filter_id));
            if st != 0 {
                return Err(format!("FwpmFilterAdd0(port {port}) failed: {st:#x}"));
            }
            Ok(filter_id)
        }
    }

    impl Drop for WfpPolicyController {
        fn drop(&mut self) {
            unsafe {
                let _ = FwpmEngineClose0(self.engine);
            }
        }
    }
}
