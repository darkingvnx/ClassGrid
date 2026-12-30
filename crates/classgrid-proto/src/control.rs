use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

/// Capabilities reported by a Student Agent during handshake so the Teacher
/// can elect optimal Tier-1 / Tier-2 Relay Nodes for the Hierarchical Relay Tree.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StudentCapabilities {
    pub computer_name: String,
    pub os_version: String,
    pub mac_address: [u8; 6],
    pub nic_speed_mbps: u32,
    pub cpu_cores: u16,
    pub ram_total_mb: u32,
    pub has_hw_h264_decode: bool,
    pub udp_media_port: u16,
    pub file_p2p_port: u16,
}

/// UDP discovery beacon sent by Teacher or Student on LAN (`239.255.42.9:49150`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiscoveryBeacon {
    pub protocol_version: u8,
    pub classroom_id: String,
    pub teacher_name: String,
    pub control_port: u16,
    pub media_multicast_group: [u8; 4],
    pub media_multicast_port: u16,
}

/// Active broadcast transport mode selected after LAN probe.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum BroadcastTransportMode {
    /// Mode A: UDP Multicast + Reed-Solomon FEC (1 stream out of Teacher NIC).
    MulticastFec,
    /// Mode B: Hierarchical UDP Relay Tree (K=4..6 fan-out, safe on unmanaged switches).
    HierarchicalRelayTree,
}

/// Relay forwarding assignment sent from Teacher to a Student Relay Node.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RelayAssignment {
    pub stream_id: u32,
    pub tier: u8,
    pub parent_addr: Option<SocketAddr>,
    /// Downstream UDP endpoints to forward raw FEC shards to (zero transcoding).
    pub children_addrs: Vec<SocketAddr>,
}

/// Student-reported result after receiving a burst of multicast probe packets.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MulticastProbeReport {
    pub probe_id: u32,
    pub received_count: u16,
    pub expected_count: u16,
    pub avg_rtt_ms: f32,
    pub cpu_idle_pct: u8,
}

/// Normalized Remote Control input event (DPI & multi-monitor safe).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum RemoteInputEvent {
    MouseMove { x_norm: f32, y_norm: f32 },
    MouseButton { button: u8, pressed: bool },
    MouseWheel { delta_y: i16 },
    KeyScanCode { scan_code: u16, extended: bool, pressed: bool },
    SendCtrlAltDel,
}

/// Multi-factor Application Blocking rule (resists renaming `.exe`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum AppRuleMatcher {
    OriginalFilename(String),
    SignerOrganization(String),
    Sha256Hex(String),
    BlockRemovableAndTemp,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppPolicy {
    pub whitelist_mode: bool,
    pub rules: Vec<AppRuleMatcher>,
}

/// Network / Web filtering policy (WFP Internet block + Local DNS domain filter).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetPolicy {
    /// When true, blocks all non-LAN outbound traffic via WFP while keeping LAN intact.
    pub block_all_internet: bool,
    /// When true, only `domains` are allowed; otherwise `domains` are blocked.
    pub domain_whitelist_mode: bool,
    pub domains: Vec<String>,
}

/// System management actions executed by Student Service.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SystemAction {
    Shutdown { delay_secs: u32, force: bool },
    Restart { delay_secs: u32, force: bool },
    Logoff,
    RunSilentCommand { command: String, args: Vec<String> },
    OpenInUserSession { target: String },
    ShowMessage { title: String, body: String },
}

/// Dual-side license lease issued by Teacher to each connected Student.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeatLeasePacket {
    pub seat_index: u32,
    pub lease_expires_unix: u64,
    /// Original vendor-signed `.cglic` token so Student independently verifies Ed25519 signature.
    pub vendor_license_token: String,
}

/// Control plane messages sent over TCP/TLS framed channel.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ControlMessage {
    /// Student -> Teacher handshake.
    Register {
        machine_id: String,
        capabilities: StudentCapabilities,
    },
    /// Teacher -> Student handshake approval with Dual-Side Seat Lease.
    RegisterAck {
        accepted: bool,
        reason: Option<String>,
        seat_lease: Option<SeatLeasePacket>,
        heartbeat_interval_ms: u32,
    },
    /// Bidirectional keepalive + lightweight telemetry.
    Heartbeat {
        machine_id: String,
        timestamp_ms: u64,
        cpu_usage_pct: u8,
        ram_usage_mb: u16,
    },
    /// Teacher -> Student: enable/disable thumbnail streaming (viewport virtualization).
    SubscribeThumbnail {
        enabled: bool,
        interval_ms: u32,
        width: u16,
        height: u16,
    },
    /// Student -> Teacher: downscaled thumbnail payload (WebP/JPEG) + content hash.
    ThumbnailFrame {
        machine_id: String,
        frame_seq: u32,
        width: u16,
        height: u16,
        xxhash64: u64,
        payload: Vec<u8>,
    },
    /// Teacher -> Student: lock/unlock student desktop with Dead-man's Switch timeout.
    SetLockScreen {
        locked: bool,
        message: String,
        failsafe_timeout_secs: u32,
    },
    /// Teacher -> Student: 1-to-1 remote input event.
    RemoteInput(RemoteInputEvent),
    /// Teacher -> Student: push App Blocking rules.
    UpdateAppPolicy(AppPolicy),
    /// Teacher -> Student: push Network / Web Blocking rules.
    UpdateNetPolicy(NetPolicy),
    /// Teacher -> Student: execute OS system task.
    ExecuteSystemAction(SystemAction),
    /// Student -> Teacher: report result of a system task.
    SystemActionResult {
        machine_id: String,
        exit_code: i32,
        stdout: String,
        stderr: String,
    },
    /// Teacher -> Student: broadcast session control.
    BroadcastControl {
        active: bool,
        stream_id: u32,
        mode: BroadcastTransportMode,
        multicast_group: Option<[u8; 4]>,
        media_port: u16,
    },
    /// Teacher -> Student: assign Relay Tree topology for Mode B.
    AssignRelayTree(RelayAssignment),
    /// Student -> Teacher: report multicast probe delivery stats.
    ProbeReport {
        machine_id: String,
        report: MulticastProbeReport,
    },
    /// Student -> Teacher: request IDR Keyframe recovery (debounced/coalesced by Teacher).
    PictureLossIndication {
        machine_id: String,
        stream_id: u32,
        last_good_frame_id: u32,
    },
    /// File transfer control messages.
    FileTransfer(crate::file_transfer::FileTransferControl),

    // ---- Group 1 (F1-F4): Student Exhibit, Audio Mute, Windowed Viewer & Annotation ----
    /// Teacher -> Student X: instruct Student X to capture & push 1 encrypted stream to Teacher
    /// so Teacher can relay it to the other 79 students with instant kill-switch moderation.
    ExhibitControl {
        active: bool,
        stream_id: u32,
        teacher_ingest_addr: SocketAddr,
        include_audio: bool,
    },
    /// Teacher -> Student(s): switch student Broadcast Viewer between Fullscreen Locked and Windowed PiP.
    SetBroadcastViewerMode(BroadcastViewerMode),
    /// Teacher -> Student(s): mute or unmute student workstation master audio output (WASAPI).
    SetAudioMute { muted: bool },
    /// Teacher -> Student(s): live screen annotation stroke overlay (normalized [0..1] coords).
    AnnotationUpdate(AnnotationCommand),

    // ---- Group 2 (F5-F9): Attendance, Help Queue, 2-Way Chat & Quick Poll ----
    /// Teacher -> Student(s): open attendance sign-in form at the start of class.
    AttendanceRequest {
        session_id: String,
        title: String,
        mandatory: bool,
    },
    /// Student -> Teacher: student submits attendance identity (used on Thumbnail Wall & Collect folders).
    AttendanceSubmit {
        session_id: String,
        machine_id: String,
        student_name: String,
        student_code: String,
        class_name: String,
    },
    /// Student -> Teacher: raise hand / request teacher help with optional description.
    RaiseHandRequest {
        machine_id: String,
        topic: String,
        timestamp_ms: u64,
    },
    /// Teacher -> Student: acknowledge / lower raised hand.
    ResolveHandRequest { machine_id: String },
    /// Bidirectional 1-to-1 or classroom broadcast chat message.
    ChatMessage {
        channel_id: String,
        sender_name: String,
        text: String,
        timestamp_ms: u64,
    },
    /// Teacher -> Student(s): push a 1-click Quick Poll / Mini Quiz.
    QuickPollLaunch {
        poll_id: u32,
        question: String,
        options: Vec<String>,
    },
    /// Student -> Teacher: submit Quick Poll selection.
    QuickPollAnswer {
        poll_id: u32,
        machine_id: String,
        option_index: u8,
    },

    // ---- Group 3 (F10-F12): Exam Hardware Isolation, Active Window Tracking & Launch All ----
    /// Teacher -> Student(s): enforce USB Mass Storage block (preserving HID mouse/keyboard) & clipboard wipe.
    SetExamHardwarePolicy {
        block_usb_storage: bool,
        clear_clipboard: bool,
    },
    /// Student -> Teacher: event-driven foreground window change notification (0% CPU polling).
    ActiveWindowChanged {
        machine_id: String,
        pid: u32,
        process_name: String,
        window_title: String,
    },
    /// Teacher -> Student(s): open a URL or whitelisted application across all/selected student sessions.
    LaunchTarget {
        target: String,
        is_url: bool,
    },

    // ---- Group 4 (F13-F15): Inventory, Diagnostics & Signed Offline LAN Auto-Updater ----
    /// Student -> Teacher: report hardware specs & disk health for Lab Inventory.
    ReportInventory(HardwareInventory),
    /// Teacher -> Student(s): offer an Ed25519-signed offline LAN agent update pushed via P2P K=4.
    SignedUpdateOffer {
        manifest_json: String,
        ed25519_signature_b64: String,
    },
}

/// Student broadcast window display mode (F3).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum BroadcastViewerMode {
    /// Fullscreen locked on top (attention mode).
    FullscreenLocked,
    /// Resizable Picture-in-Picture window so student can follow along while coding/practicing.
    WindowedPip { width: u16, height: u16 },
}

/// Live screen annotation commands (F3).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AnnotationCommand {
    AddStroke {
        stroke_id: u32,
        color_rgba: u32,
        thickness_px: f32,
        /// Normalized `[0.0 .. 1.0]` polyline vertices `(x, y)`.
        points: Vec<(f32, f32)>,
    },
    UndoLast,
    ClearAll,
}

/// Hardware & storage health snapshot reported by each Student PC for Lab IT Inventory (F15).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HardwareInventory {
    pub machine_id: String,
    pub computer_name: String,
    pub cpu_model: String,
    pub ram_total_mb: u32,
    pub disk_total_gb: f32,
    pub disk_free_gb: f32,
    pub os_version: String,
    pub nic_speed_mbps: u32,
    pub mac_address: [u8; 6],
    pub agent_version: String,
}
