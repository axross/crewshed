//! errors as they travel: the JSON-RPC error object and the `data` that every error
//! carries.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::loss::Loss;

/// the JSON-RPC `code` of an error.
pub mod code {
    /// a line that is not JSON.
    pub const PARSE_ERROR: i64 = -32700;
    /// a message that is not a valid JSON-RPC request, or a batch.
    pub const INVALID_REQUEST: i64 = -32600;
    /// an unknown method.
    pub const METHOD_NOT_FOUND: i64 = -32601;
    /// an unknown parameter or word, or a parameter with a wrong value.
    pub const INVALID_PARAMS: i64 = -32602;
    /// a fault of the core.
    pub const INTERNAL_ERROR: i64 = -32603;
    /// every other error.
    pub const SERVER_ERROR: i64 = -32000;
}

/// what kind of error it is; a closed set, each with an exit code of the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Internal,
    Unsupported,
    InvalidInput,
    ConfirmationRequired,
    Refused,
    Busy,
    Conflict,
    NotFound,
    Unavailable,
    Credential,
    Failed,
    Cancelled,
    Usage,
    CoreNotRunning,
    CoreBlocked,
    OutcomeUnknown,
}

/// whether a retry can help; a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Retry {
    No,
    Later,
    AfterChange,
}

macro_rules! reason_codes {
    ($($code:ident: $category:ident, $retry:ident;)*) => {
        /// the reason codes of this version, those of a client's own errors included.
        /// more can be added.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum ReasonCode {
            $($code,)*
        }

        impl ReasonCode {
            pub const ALL: &[Self] = &[$(Self::$code),*];

            #[must_use]
            pub fn category(self) -> Category {
                match self {
                    $(Self::$code => Category::$category,)*
                }
            }

            #[must_use]
            pub fn retry(self) -> Retry {
                match self {
                    $(Self::$code => Retry::$retry,)*
                }
            }
        }
    };
}

reason_codes! {
    InvalidMessage: Internal, No;
    CoreFault: Internal, No;
    UnknownMethod: Unsupported, AfterChange;
    UnknownParameter: Unsupported, AfterChange;
    UnknownWord: Unsupported, AfterChange;
    NoCommonVersion: Unsupported, AfterChange;
    InvalidParameter: InvalidInput, AfterChange;
    ConfigInvalid: InvalidInput, AfterChange;
    ConfigUnusable: InvalidInput, AfterChange;
    NoConfiguration: InvalidInput, AfterChange;
    TokenInvalid: InvalidInput, AfterChange;
    MessageTooLong: InvalidInput, AfterChange;
    LossNotAccepted: ConfirmationRequired, AfterChange;
    RunnersWouldStayStopped: ConfirmationRequired, AfterChange;
    JobsRunning: Refused, Later;
    StopWaiting: Refused, Later;
    CoreStopping: Refused, Later;
    TooManyConnections: Refused, Later;
    TooSlow: Refused, Later;
    HandshakeRequired: Refused, AfterChange;
    MarshalRunning: Refused, AfterChange;
    UseSettings: Refused, AfterChange;
    FixedKey: Refused, AfterChange;
    ConfigFileForm: Refused, AfterChange;
    ImageUnusable: Refused, AfterChange;
    HostUnsupported: Refused, AfterChange;
    SubscriptionLimit: Refused, AfterChange;
    WaitLimit: Refused, Later;
    NotCancellable: Refused, No;
    Busy: Busy, Later;
    RequestKeyReused: Conflict, AfterChange;
    ConfigChanged: Conflict, AfterChange;
    FileExists: Conflict, AfterChange;
    UnknownOperation: NotFound, No;
    UnknownPool: NotFound, No;
    UnknownVolume: NotFound, No;
    UnknownLog: NotFound, No;
    EarlierRun: NotFound, No;
    DockerUnreachable: Unavailable, Later;
    TartUnreachable: Unavailable, Later;
    GithubUnreachable: Unavailable, Later;
    TokenMissing: Credential, AfterChange;
    TokenRejected: Credential, AfterChange;
    TokenUnreadable: Credential, AfterChange;
    StoreFailed: Credential, AfterChange;
    OperationFailed: Failed, AfterChange;
    NoPoolStarted: Failed, AfterChange;
    CheckFailed: Failed, AfterChange;
    Slept: Failed, AfterChange;
    NetworkChanged: Failed, AfterChange;
    RestartLimit: Failed, AfterChange;
    AnswerTooLarge: Failed, No;
    Cancelled: Cancelled, Later;
    InvalidArguments: Usage, AfterChange;
    NotATerminal: Usage, AfterChange;
    NoCore: CoreNotRunning, AfterChange;
    AccessDenied: CoreBlocked, AfterChange;
    Sandboxed: CoreBlocked, AfterChange;
    AnswerLost: OutcomeUnknown, AfterChange;
    CoreSilent: Unavailable, Later;
    OtherUser: Refused, AfterChange;
    CurrentGui: Refused, AfterChange;
    NotSignedIn: Refused, AfterChange;
    JobForbidsBreakaway: Refused, AfterChange;
    CannotDropRights: Refused, AfterChange;
    CoreEnded: Failed, AfterChange;
    CoreTooOld: Unsupported, AfterChange;
    NotConfirmed: ConfirmationRequired, AfterChange;
}

/// a reason code, of which more can be added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Reason {
    Known(ReasonCode),
    /// one that this reader does not know.
    Other(String),
}

impl From<ReasonCode> for Reason {
    fn from(code: ReasonCode) -> Self {
        Self::Known(code)
    }
}

/// the `error` object of an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcError {
    /// one of [`code`].
    pub code: i64,
    pub message: String,
    pub data: ErrorData,
}

impl RpcError {
    /// an error that a client or a core knows of itself, with what to do about it.
    #[must_use]
    pub fn of(reason: ReasonCode, message: impl Into<String>, next_step: &str) -> Self {
        Self {
            code: code::SERVER_ERROR,
            message: message.into(),
            data: ErrorData {
                next_step: Some(next_step.to_string()),
                ..ErrorData::new(reason)
            },
        }
    }
}

/// the `data` of an error, and the `error` of a failed operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorData {
    pub category: Category,
    pub reason: Reason,
    pub retry: Retry,
    /// the place in the input.
    pub place: Option<String>,
    pub next_step: Option<String>,
    /// what would be lost, for `confirmation_required`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<Box<Loss>>,
    /// what is wrong with an invalid configuration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problems: Option<Vec<Problem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problems_omitted: Option<u32>,
    /// the failure of the token store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<StoreFault>,
}

impl ErrorData {
    /// the data of an error for `code`, with its category and retry and nothing else.
    #[must_use]
    pub fn new(code: ReasonCode) -> Self {
        Self {
            category: code.category(),
            reason: code.into(),
            retry: code.retry(),
            place: None,
            next_step: None,
            preview: None,
            problems: None,
            problems_omitted: None,
            store: None,
        }
    }
}

/// one problem of a configuration. a problem with an unknown key never holds its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Problem {
    /// the TOML key path, such as `pool[1].runners`, when the problem names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub message: String,
}

/// a failure of the token store; neither field ever holds a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StoreFault {
    /// `needs_user`, `access_refused` or `other`; more can be added.
    pub kind: String,
    /// the system's own code, where it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<i64>,
}
