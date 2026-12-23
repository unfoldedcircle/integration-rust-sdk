//! The error type of the library.

use std::net::SocketAddr;

/// An error of the library.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The driver could not listen on its address, for example because it is in use.
    #[error("cannot listen on {addr}: {source}")]
    Bind {
        /// The address that could not be bound.
        addr: SocketAddr,
        /// The error of the operating system.
        #[source]
        source: std::io::Error,
    },
    /// An environment variable that configures the driver has a value that cannot be used.
    #[error("invalid value of the environment variable {name}: {value}")]
    InvalidEnvironment {
        /// The name of the variable.
        name: &'static str,
        /// Its value.
        value: String,
    },
    /// A setting of the [`IntegrationBuilder`](crate::IntegrationBuilder) cannot be used. The
    /// text names the problem.
    #[error("invalid setting: {0}")]
    InvalidSetting(String),
    /// The driver metadata is incomplete, not valid JSON, or breaks a rule of the Integration
    /// API. The text names the problem.
    #[error("invalid driver metadata: {0}")]
    InvalidMetadata(String),
    /// An entity with this id exists already.
    #[error("an entity with the id `{0}` exists already")]
    DuplicateEntity(String),
    /// There is no entity with this id; it was removed.
    #[error("there is no entity with the id `{0}`")]
    UnknownEntity(String),
    /// The definition of an entity cannot be used. The text names the problem.
    #[error("invalid entity: {0}")]
    InvalidEntity(String),
    /// A device with this id exists already.
    #[error("a device with the id `{0}` exists already")]
    DuplicateDevice(String),
    /// There is no device with this id; it was removed.
    #[error("there is no device with the id `{0}`")]
    UnknownDevice(String),
    /// The certificate or the private key for secure WebSocket cannot be used. The text names
    /// the problem.
    #[cfg(feature = "tls")]
    #[error("invalid TLS configuration: {0}")]
    Tls(String),
    /// The integration is not running anymore, so the call had no effect.
    #[error("the integration has stopped")]
    Stopped,
}

/// The text code of an error response: the reason of the error as a name, next to its status
/// code.
///
/// An error response of the Integration API has a status code, as in HTTP, and a text code.
/// The text code refines the status code: each one belongs to exactly one status code, and a
/// client that does not know a text code acts on the status code. The names are those of the
/// Integration API.
///
/// The library takes the code from the error a driver returns, such as a
/// [`CommandError`](crate::entity::CommandError), and names a finer reason where it knows
/// one:
///
/// - A request for the entities that cannot be answered because a [hub](crate::hub) was never
///   loaded gets [`EntitiesLoading`](Self::EntitiesLoading) while the hub connects or is
///   read, [`DeviceUnauthorized`](Self::DeviceUnauthorized) or
///   [`DeviceUnreachable`](Self::DeviceUnreachable) if the driver reported the hub so, else
///   [`ServiceUnavailable`](Self::ServiceUnavailable).
/// - A command handler or media browser that answers
///   [`CommandError::ServiceUnavailable`](crate::entity::CommandError::ServiceUnavailable) for
///   an entity of a device that is [unreachable](crate::DeviceConnection::Unreachable) or
///   [refused the credentials](crate::DeviceConnection::Unauthorized) gets the code of that
///   connection.
///
/// ```
/// use ucr_integration::ErrorCode;
/// use ucr_integration::entity::CommandError;
///
/// let error = CommandError::DeviceUnreachable("no answer from the bridge".into());
/// assert_eq!(error.code(), ErrorCode::DeviceUnreachable);
/// assert_eq!(error.code().as_str(), "DEVICE_UNREACHABLE");
/// // A client that does not know the code sees the status code.
/// assert_eq!(error.code().status(), 503);
/// assert_eq!(ErrorCode::ServiceUnavailable.status(), 503);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorCode {
    /// `BAD_REQUEST`, status 400: the request or its data is not valid.
    BadRequest,
    /// `UNAUTHORIZED`, status 401: the Remote has not authenticated.
    Unauthorized,
    /// `NOT_FOUND`, status 404: what the request names does not exist.
    NotFound,
    /// `TIMEOUT`, status 408: the device did not answer in time.
    Timeout,
    /// `CONFLICT`, status 409: the request conflicts with one that is running.
    Conflict,
    /// `INTERNAL_ERROR`, status 500: the driver failed for another reason.
    InternalError,
    /// `NOT_IMPLEMENTED`, status 501: the driver or the entity does not support the request.
    NotImplemented,
    /// `SERVICE_UNAVAILABLE`, status 503: not available at the moment, without a finer reason.
    ServiceUnavailable,
    /// `DEVICE_UNREACHABLE`, status 503: the driver cannot reach the device or hub behind the
    /// request.
    DeviceUnreachable,
    /// `DEVICE_UNAUTHORIZED`, status 503: the device or hub refused the credentials of the
    /// driver. Not 401, which is about the credentials of the Remote itself.
    DeviceUnauthorized,
    /// `ENTITIES_LOADING`, status 503: the driver is connecting to a hub or reading its
    /// entities, so they are not known yet. Asking again soon helps.
    EntitiesLoading,
}

impl ErrorCode {
    /// The status code the text code is sent with, such as 503 for
    /// [`DeviceUnreachable`](Self::DeviceUnreachable).
    pub fn status(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::Unauthorized => 401,
            Self::NotFound => 404,
            Self::Timeout => 408,
            Self::Conflict => 409,
            Self::InternalError => 500,
            Self::NotImplemented => 501,
            Self::ServiceUnavailable
            | Self::DeviceUnreachable
            | Self::DeviceUnauthorized
            | Self::EntitiesLoading => 503,
        }
    }

    /// The code as it is sent, such as `DEVICE_UNREACHABLE`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BadRequest => "BAD_REQUEST",
            Self::Unauthorized => "UNAUTHORIZED",
            Self::NotFound => "NOT_FOUND",
            Self::Timeout => "TIMEOUT",
            Self::Conflict => "CONFLICT",
            Self::InternalError => "INTERNAL_ERROR",
            Self::NotImplemented => "NOT_IMPLEMENTED",
            Self::ServiceUnavailable => "SERVICE_UNAVAILABLE",
            Self::DeviceUnreachable => "DEVICE_UNREACHABLE",
            Self::DeviceUnauthorized => "DEVICE_UNAUTHORIZED",
            Self::EntitiesLoading => "ENTITIES_LOADING",
        }
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_has_one_status_and_its_name() {
        let codes = [
            (ErrorCode::BadRequest, 400, "BAD_REQUEST"),
            (ErrorCode::Unauthorized, 401, "UNAUTHORIZED"),
            (ErrorCode::NotFound, 404, "NOT_FOUND"),
            (ErrorCode::Timeout, 408, "TIMEOUT"),
            (ErrorCode::Conflict, 409, "CONFLICT"),
            (ErrorCode::InternalError, 500, "INTERNAL_ERROR"),
            (ErrorCode::NotImplemented, 501, "NOT_IMPLEMENTED"),
            (ErrorCode::ServiceUnavailable, 503, "SERVICE_UNAVAILABLE"),
            (ErrorCode::DeviceUnreachable, 503, "DEVICE_UNREACHABLE"),
            (ErrorCode::DeviceUnauthorized, 503, "DEVICE_UNAUTHORIZED"),
            (ErrorCode::EntitiesLoading, 503, "ENTITIES_LOADING"),
        ];
        for (code, status, name) in codes {
            assert_eq!(code.status(), status, "{name}");
            assert_eq!(code.as_str(), name);
            assert_eq!(code.to_string(), name);
        }
        let names: std::collections::HashSet<_> = codes.iter().map(|code| code.2).collect();
        assert_eq!(names.len(), codes.len());
    }

    #[test]
    fn display_texts() {
        let bind = Error::Bind {
            addr: "127.0.0.1:9090".parse().unwrap(),
            source: std::io::Error::new(std::io::ErrorKind::AddrInUse, "address in use"),
        };
        assert_eq!(
            bind.to_string(),
            "cannot listen on 127.0.0.1:9090: address in use"
        );
        assert_eq!(
            Error::InvalidMetadata("missing field `version`".into()).to_string(),
            "invalid driver metadata: missing field `version`"
        );
        assert_eq!(
            Error::DuplicateEntity("switch.desk".into()).to_string(),
            "an entity with the id `switch.desk` exists already"
        );
        assert_eq!(
            Error::UnknownEntity("switch.desk".into()).to_string(),
            "there is no entity with the id `switch.desk`"
        );
        assert_eq!(
            Error::InvalidEntity("no id".into()).to_string(),
            "invalid entity: no id"
        );
        assert_eq!(
            Error::DuplicateDevice("bridge-1".into()).to_string(),
            "a device with the id `bridge-1` exists already"
        );
        assert_eq!(
            Error::UnknownDevice("bridge-1".into()).to_string(),
            "there is no device with the id `bridge-1`"
        );
        let environment = Error::InvalidEnvironment {
            name: "UC_INTEGRATION_HTTP_PORT",
            value: "abc".into(),
        };
        assert_eq!(
            environment.to_string(),
            "invalid value of the environment variable UC_INTEGRATION_HTTP_PORT: abc"
        );
        assert_eq!(Error::Stopped.to_string(), "the integration has stopped");
    }
}
