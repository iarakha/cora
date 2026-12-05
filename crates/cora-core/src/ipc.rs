//! Chrome <-> core IPC contract (docs/03 §2.4.1).

use crate::palette::{AutocompleteMatch, PaletteAction, PaletteGroup};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const PROTOCOL_VERSION: u8 = 1;
pub const MAX_IPC_BYTES: usize = 64 * 1024;

/// Integer identifier for an open tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(pub u64);

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum IpcError {
    #[error("ipc payload exceeds {MAX_IPC_BYTES} bytes")]
    TooLarge,
    #[error("invalid ipc json: {0}")]
    InvalidJson(String),
    #[error("unsupported protocol version {0}")]
    UnsupportedVersion(u8),
}

/// Request sent from chrome (`window.ipc.postMessage`) to core.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub v: u8,
    pub id: u64,
    #[serde(flatten)]
    pub cmd: Command,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "cmd", content = "args", rename_all = "snake_case")]
pub enum Command {
    ChromeReady {
        fcp_ms: Option<f64>,
    },
    TabNew {
        url: Option<String>,
    },
    TabActivate {
        tab: TabId,
    },
    TabClose {
        tab: TabId,
    },
    TabReopen,
    TabPin {
        tab: TabId,
        pinned: bool,
    },
    TabMove {
        tab: TabId,
        pinned: bool,
        index: usize,
    },
    TabDuplicate {
        tab: TabId,
    },
    TabMuteToggle {
        tab: TabId,
    },
    TabCloseOthers {
        keep: TabId,
    },
    TabCloseBelow {
        tab: TabId,
    },
    TabMoveToNewWindow {
        tab: TabId,
    },
    Navigate {
        input: String,
    },
    NavBack,
    NavForward,
    Reload,
    Stop,
    FindQuery {
        query: String,
        case_sensitive: bool,
    },
    FindNext,
    FindPrev,
    FindClear,
    FocusContent,
    SidebarToggle,
    SidebarSet {
        collapsed: bool,
    },
    SidebarPeek {
        peeking: bool,
    },
    PaletteOpen {
        mode: String,
    },
    PaletteQuery {
        query: String,
    },
    PaletteExecute {
        action: PaletteAction,
        new_tab: bool,
    },
    OverviewOpen,
    OverlayClose,
    AutocompleteQuery {
        prefix: String,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct TabView {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub favicon: Option<String>,
    pub loading: bool,
    pub pinned: bool,
    pub audio_playing: bool,
    pub muted: bool,
    pub unread: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SecurityState {
    Secure,
    Warning,
    Neutral,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorInfo {
    pub code: &'static str,
    pub message: String,
}

/// Event pushed from core to chrome (`window.cora.onEvent(<json>)`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Response {
        id: u64,
        ok: bool,
        error: Option<ErrorInfo>,
    },
    TabsChanged {
        tabs: Vec<TabView>,
        active: Option<TabId>,
    },
    SidebarState {
        collapsed: bool,
        peeking: bool,
        width: u32,
    },
    NavState {
        tab: TabId,
        url: String,
        title: String,
        loading: bool,
        can_back: bool,
        can_forward: bool,
        security: SecurityState,
    },
    FocusAddressBar,
    OpenFindBar,
    FindResult {
        tab: TabId,
        query: String,
        active_match: usize,
        total_matches: usize,
    },
    OpenPalette {
        mode: String,
    },
    PaletteResults {
        query: String,
        groups: Vec<PaletteGroup>,
    },
    OpenOverview,
    CloseOverlays,
    AutocompleteSuggestion {
        suggestion: Option<AutocompleteMatch>,
    },
}

/// Parse and validate a chrome IPC message body.
pub fn parse_request(body: &str) -> Result<Request, IpcError> {
    if body.len() > MAX_IPC_BYTES {
        return Err(IpcError::TooLarge);
    }
    let req: Request =
        serde_json::from_str(body).map_err(|e| IpcError::InvalidJson(e.to_string()))?;
    if req.v != PROTOCOL_VERSION {
        return Err(IpcError::UnsupportedVersion(req.v));
    }
    Ok(req)
}

/// Encode an event as a safe JS call using `serde_json` literal serialization.
pub fn encode_event_js(event: &Event) -> Result<String, IpcError> {
    let json = serde_json::to_string(event).map_err(|e| IpcError::InvalidJson(e.to_string()))?;
    Ok(format!("window.cora && window.cora.onEvent({json});"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn parses_valid_requests_and_rejects_bad_ones() {
        let req =
            parse_request(r#"{"v":1,"id":7,"cmd":"navigate","args":{"input":"example.com"}}"#)
                .unwrap();
        assert_eq!(req.id, 7);
        assert_eq!(
            req.cmd,
            Command::Navigate {
                input: "example.com".into()
            }
        );

        assert_eq!(
            parse_request(r#"{"v":2,"id":1,"cmd":"reload"}"#),
            Err(IpcError::UnsupportedVersion(2))
        );
        assert!(matches!(
            parse_request(r#"{"v":1,"id":1,"cmd":"reload","extra":1}"#),
            Err(IpcError::InvalidJson(_))
        ));
        let big = "a".repeat(MAX_IPC_BYTES + 1);
        assert_eq!(parse_request(&big), Err(IpcError::TooLarge));
    }

    #[test]
    fn encodes_event_with_escaped_json_literal() {
        let js = encode_event_js(&Event::NavState {
            tab: TabId(1),
            url: "https://example.com/".into(),
            title: "Hello \"</script>".into(),
            loading: false,
            can_back: true,
            can_forward: false,
            security: SecurityState::Secure,
        })
        .unwrap();
        assert!(js.starts_with("window.cora && window.cora.onEvent("));
        assert!(js.ends_with(");"));
        assert!(js.contains(r#"\"</script>"#));
    }

    #[test]
    fn parses_pinned_and_move_commands() {
        let pin = parse_request(r#"{"v":1,"id":2,"cmd":"tab_pin","args":{"tab":3,"pinned":true}}"#)
            .unwrap();
        assert_eq!(
            pin.cmd,
            Command::TabPin {
                tab: TabId(3),
                pinned: true
            }
        );

        let mv = parse_request(
            r#"{"v":1,"id":3,"cmd":"tab_move","args":{"tab":3,"pinned":false,"index":1}}"#,
        )
        .unwrap();
        assert_eq!(
            mv.cmd,
            Command::TabMove {
                tab: TabId(3),
                pinned: false,
                index: 1
            }
        );

        let dup =
            parse_request(r#"{"v":1,"id":4,"cmd":"tab_duplicate","args":{"tab":1}}"#).unwrap();
        assert_eq!(dup.cmd, Command::TabDuplicate { tab: TabId(1) });
    }
}
