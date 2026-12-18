use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Standard ISO 14229-1 Negative Response Codes (NRC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NegativeResponseCode {
    GeneralReject,
    ServiceNotSupported,
    SubFunctionNotSupported,
    IncorrectMessageLengthOrInvalidFormat,
    ResponseTooLong,
    BusyRepeatRequest,
    ConditionsNotCorrect,
    RequestSequenceError,
    RequestOutOfRange,
    SecurityAccessDenied,
    InvalidKey,
    ExceededNumberOfAttempts,
    RequiredTimeDelayNotExpired,
    GeneralProgrammingFailure,
    ResponsePending,
    SubFunctionNotSupportedInActiveSession,
    ServiceNotSupportedInActiveSession,
    Unknown(u8),
}

impl From<u8> for NegativeResponseCode {
    fn from(code: u8) -> Self {
        match code {
            0x10 => Self::GeneralReject,
            0x11 => Self::ServiceNotSupported,
            0x12 => Self::SubFunctionNotSupported,
            0x13 => Self::IncorrectMessageLengthOrInvalidFormat,
            0x14 => Self::ResponseTooLong,
            0x21 => Self::BusyRepeatRequest,
            0x22 => Self::ConditionsNotCorrect,
            0x24 => Self::RequestSequenceError,
            0x31 => Self::RequestOutOfRange,
            0x33 => Self::SecurityAccessDenied,
            0x35 => Self::InvalidKey,
            0x36 => Self::ExceededNumberOfAttempts,
            0x37 => Self::RequiredTimeDelayNotExpired,
            0x72 => Self::GeneralProgrammingFailure,
            0x78 => Self::ResponsePending,
            0x7E => Self::SubFunctionNotSupportedInActiveSession,
            0x7F => Self::ServiceNotSupportedInActiveSession,
            other => Self::Unknown(other),
        }
    }
}

impl NegativeResponseCode {
    pub fn as_u8(self) -> u8 {
        match self {
            Self::GeneralReject => 0x10,
            Self::ServiceNotSupported => 0x11,
            Self::SubFunctionNotSupported => 0x12,
            Self::IncorrectMessageLengthOrInvalidFormat => 0x13,
            Self::ResponseTooLong => 0x14,
            Self::BusyRepeatRequest => 0x21,
            Self::ConditionsNotCorrect => 0x22,
            Self::RequestSequenceError => 0x24,
            Self::RequestOutOfRange => 0x31,
            Self::SecurityAccessDenied => 0x33,
            Self::InvalidKey => 0x35,
            Self::ExceededNumberOfAttempts => 0x36,
            Self::RequiredTimeDelayNotExpired => 0x37,
            Self::GeneralProgrammingFailure => 0x72,
            Self::ResponsePending => 0x78,
            Self::SubFunctionNotSupportedInActiveSession => 0x7E,
            Self::ServiceNotSupportedInActiveSession => 0x7F,
            Self::Unknown(v) => v,
        }
    }
}

impl std::fmt::Display for NegativeResponseCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} (0x{:02X})", self, self.as_u8())
    }
}

#[derive(Debug, Error)]
pub enum DiagError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Timeout waiting for response")]
    Timeout,

    #[error("Invalid DoIP header: version=0x{version:02X}, inverse=0x{inverse:02X}")]
    InvalidDoipHeader { version: u8, inverse: u8 },

    #[error("DoIP payload too short: expected at least {expected} bytes, got {actual}")]
    PayloadTooShort { expected: usize, actual: usize },

    #[error("DoIP payload exceeds maximum allowed size ({0} bytes)")]
    PayloadTooLarge(usize),

    #[error("DoIP routing activation rejected with code 0x{0:02X}")]
    RoutingActivationRejected(u8),

    #[error("DoIP diagnostic message NACK with code 0x{0:02X}")]
    DiagnosticNack(u8),

    #[error("DoIP generic NACK with code 0x{0:02X}")]
    GenericNack(u8),

    #[error("UDS negative response for service 0x{service:02X}: {nrc}")]
    UdsNegativeResponse {
        service: u8,
        nrc: NegativeResponseCode,
    },

    #[error("Unexpected UDS response SID: expected 0x{expected:02X}, got 0x{actual:02X}")]
    UnexpectedResponseSid { expected: u8, actual: u8 },

    #[error("Malformed UDS response: {0}")]
    MalformedUds(String),

    #[error("Not connected")]
    NotConnected,
}

pub type Result<T> = std::result::Result<T, DiagError>;
