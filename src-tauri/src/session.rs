use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use log::{info, warn};
use tapo::TapoResponseError;
use tokio::sync::{Mutex, RwLock};

/// How often saved strips are tried, and the shortest time between two automatic logins after a
/// failed one.
pub const RECONNECT_INTERVAL: Duration = Duration::from_secs(60);

// ============ Errors ============

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ErrorKind {
    /// The strip no longer knows the session, so logging in again helps.
    Expired,
    /// The strip refused the login. Repeating it can lock the strip.
    Refused,
    Other,
}

pub fn sort_error(error: &tapo::Error) -> ErrorKind {
    match error {
        tapo::Error::Tapo(
            TapoResponseError::Unauthorized { kind: "SESSION_TIMEOUT" | "SESSION_EXPIRED" | "TPAP_SESSION_INVALID", .. }
            | TapoResponseError::DeviceError { kind: "TPAP_SESSION_INVALID", .. },
        ) => ErrorKind::Expired,
        tapo::Error::Tapo(TapoResponseError::Unauthorized { .. }) => ErrorKind::Refused,
        _ => ErrorKind::Other,
    }
}

/// A library error that has been sorted, with the message for the user.
#[derive(Debug)]
pub struct StripError {
    pub kind: ErrorKind,
    pub message: String,
}

impl StripError {
    pub fn with_context(context: &str, error: tapo::Error) -> Self {
        Self { kind: sort_error(&error), message: format!("{}: {}", context, error) }
    }
}

impl From<tapo::Error> for StripError {
    fn from(error: tapo::Error) -> Self {
        Self { kind: sort_error(&error), message: error.to_string() }
    }
}

impl From<String> for StripError {
    fn from(message: String) -> Self {
        Self { kind: ErrorKind::Other, message }
    }
}

// ============ Strip State ============

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StripStatus {
    pub connected: bool,
    pub login_refused: bool,
}

/// What the app knows about one strip, also while it is not connected.
pub struct StripState {
    pub ip: String,
    /// Held while connecting the strip. Lock it before the login state and the device manager.
    /// Renewing a session does not lock it.
    pub connecting: Mutex<()>,
    login_refused: AtomicBool,
    /// Why the strip last failed to connect, or `None` once it has connected. Used to log a
    /// repeated failure once per reason, and again after the strip has connected in between.
    last_failure_reason: std::sync::Mutex<Option<String>>,
    /// What the interface was last told.
    shown_status: std::sync::Mutex<StripStatus>,
}

impl StripState {
    fn new(ip: &str) -> Self {
        Self {
            ip: ip.to_string(),
            connecting: Mutex::new(()),
            login_refused: AtomicBool::new(false),
            last_failure_reason: std::sync::Mutex::new(None),
            shown_status: Default::default(),
        }
    }

    /// While this is true, the app must not log in by itself.
    pub fn login_refused(&self) -> bool {
        self.login_refused.load(Ordering::SeqCst)
    }

    /// Only for something the user did.
    pub fn allow_login(&self) {
        self.login_refused.store(false, Ordering::SeqCst);
    }

    /// Stops the automatic logins if the strip refused this one.
    pub fn note_failed_login(&self, error: &StripError) {
        if error.kind == ErrorKind::Refused {
            self.login_refused.store(true, Ordering::SeqCst);
            warn!("{} refused the login, no further automatic attempt: {}", self.ip, error.message);
        }
    }

    /// Remembers the reason and returns whether it is new, so the caller logs it once per
    /// distinct reason, and again after the strip has connected in between.
    pub fn note_connection_failure(&self, reason: &str) -> bool {
        let mut last = self.last_failure_reason.lock().unwrap();
        if last.as_deref() == Some(reason) {
            return false;
        }
        *last = Some(reason.to_string());
        true
    }

    /// Clears the last failure reason, and returns whether the strip had failed before, so that
    /// its return is logged once.
    pub fn note_connected(&self) -> bool {
        self.last_failure_reason.lock().unwrap().take().is_some()
    }

    /// Returns whether the interface showed something else before.
    pub fn update_shown_status(&self, status: StripStatus) -> bool {
        let mut shown_status = self.shown_status.lock().unwrap();
        std::mem::replace(&mut *shown_status, status) != status
    }
}

/// The state of every strip by IP address. Entries stay, so that two attempts always share one.
#[derive(Default)]
pub struct StripStates(std::sync::Mutex<HashMap<String, Arc<StripState>>>);

impl StripStates {
    pub fn get(&self, ip: &str) -> Arc<StripState> {
        let mut states = self.0.lock().unwrap();
        states.entry(ip.to_string()).or_insert_with(|| Arc::new(StripState::new(ip))).clone()
    }

    pub fn allow_all_logins(&self) {
        self.0.lock().unwrap().values().for_each(|state| state.allow_login());
    }
}

// ============ Session ============

/// Who asks for a new session. The user may try again at once.
#[derive(Clone, Copy, PartialEq)]
pub enum RenewalReason {
    Expired,
    RequestedByUser,
}

/// The logged-in connection to one strip, which is replaced when the strip says it has expired.
pub struct Session<Handle> {
    handle: RwLock<Arc<Handle>>,
    pub strip_state: Arc<StripState>,
    /// Held while logging in, which locks nothing else, so callers may hold their own locks.
    /// Contains when the last automatic login failed.
    renewal: Mutex<Option<Instant>>,
}

impl<Handle> Session<Handle> {
    pub fn new(handle: Handle, strip_state: Arc<StripState>) -> Self {
        Self { handle: RwLock::new(Arc::new(handle)), strip_state, renewal: Mutex::new(None) }
    }

    pub async fn current_handle(&self) -> Arc<Handle> {
        self.handle.read().await.clone()
    }

    /// Runs the operation. If the session has expired, logs in once and repeats it once.
    pub async fn run<Reply, OperationFuture, LoginFuture>(
        &self,
        log_in: impl FnOnce() -> LoginFuture,
        operation: impl Fn(Arc<Handle>) -> OperationFuture,
    ) -> Result<Reply, StripError>
    where
        OperationFuture: Future<Output = Result<Reply, StripError>>,
        LoginFuture: Future<Output = Result<Handle, StripError>>,
    {
        let used_handle = self.current_handle().await;
        let expired_error = match operation(used_handle.clone()).await {
            Err(error) if error.kind == ErrorKind::Expired => error,
            result => return result,
        };
        match self.renew(&used_handle, RenewalReason::Expired, log_in).await? {
            Some(renewed_handle) => operation(renewed_handle).await,
            None => Err(expired_error),
        }
    }

    /// Replaces the session, unless another call has done so since `used_handle` was taken.
    /// Returns `None` when logging in is not allowed now.
    pub async fn renew<LoginFuture>(
        &self,
        used_handle: &Arc<Handle>,
        reason: RenewalReason,
        log_in: impl FnOnce() -> LoginFuture,
    ) -> Result<Option<Arc<Handle>>, StripError>
    where
        LoginFuture: Future<Output = Result<Handle, StripError>>,
    {
        let mut last_failure = self.renewal.lock().await;
        let current_handle = self.current_handle().await;
        if !Arc::ptr_eq(&current_handle, used_handle) {
            return Ok(Some(current_handle));
        }
        // Without the pause, the read every 2 seconds would repeat a login that keeps failing
        let is_paused = reason == RenewalReason::Expired
            && last_failure.is_some_and(|failed_at| failed_at.elapsed() < RECONNECT_INTERVAL);
        if self.strip_state.login_refused() || is_paused {
            return Ok(None);
        }

        match log_in().await {
            Ok(handle) => {
                let renewed_handle = Arc::new(handle);
                *self.handle.write().await = renewed_handle.clone();
                *last_failure = None;
                info!("Renewed the session with {}", self.strip_state.ip);
                Ok(Some(renewed_handle))
            }
            Err(error) => {
                *last_failure = (reason == RenewalReason::Expired).then(Instant::now);
                self.strip_state.note_failed_login(&error);
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tokio::task::yield_now;

    fn unauthorized(kind: &'static str) -> tapo::Error {
        tapo::Error::Tapo(TapoResponseError::Unauthorized { kind, description: String::new() })
    }

    fn device_error(kind: &'static str) -> tapo::Error {
        tapo::Error::Tapo(TapoResponseError::DeviceError { code: -1, kind })
    }

    /// A strip that only knows sessions from `oldest_valid_session` on, and counts the logins.
    struct TestStrip {
        session: Session<usize>,
        oldest_valid_session: usize,
        login_error: Option<&'static str>,
        login_count: AtomicUsize,
    }

    impl TestStrip {
        /// Starts with session 0, and every login returns the next one.
        fn new(oldest_valid_session: usize, login_error: Option<&'static str>) -> Self {
            Self {
                session: Session::new(0, Arc::new(StripState::new("test strip"))),
                oldest_valid_session,
                login_error,
                login_count: AtomicUsize::new(0),
            }
        }

        async fn log_in(&self) -> Result<usize, StripError> {
            let session_number = self.login_count.fetch_add(1, Ordering::SeqCst) + 1;
            yield_now().await;
            match self.login_error {
                Some("DEVICE_ERROR") => Err(device_error("UNKNOWN").into()),
                Some(kind) => Err(unauthorized(kind).into()),
                None => Ok(session_number),
            }
        }

        /// Returns the number of the session that worked.
        async fn call(&self) -> Result<usize, ErrorKind> {
            self.session.run(|| self.log_in(), move |session_number| async move {
                yield_now().await;
                if *session_number < self.oldest_valid_session {
                    return Err(unauthorized("SESSION_TIMEOUT").into());
                }
                Ok(*session_number)
            }).await.map_err(|error| error.kind)
        }

        fn login_count(&self) -> usize {
            self.login_count.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn expired_sessions_are_sorted() {
        for kind in ["SESSION_TIMEOUT", "SESSION_EXPIRED", "TPAP_SESSION_INVALID"] {
            assert_eq!(sort_error(&unauthorized(kind)), ErrorKind::Expired, "{kind}");
        }
        assert_eq!(sort_error(&device_error("TPAP_SESSION_INVALID")), ErrorKind::Expired);
    }

    #[test]
    fn refused_logins_are_sorted() {
        for kind in ["LOGIN", "FORBIDDEN", "HASH_MISMATCH", "TPAP_HASH_MISMATCH", "TPAP_CREDENTIALS", "TPAP_AUTH_ATTEMPTS_LIMIT"] {
            assert_eq!(sort_error(&unauthorized(kind)), ErrorKind::Refused, "{kind}");
        }
    }

    #[test]
    fn other_errors_are_sorted() {
        let http_error = TapoResponseError::HttpError { status_code: 500, description: String::new() };
        for error in [
            device_error("UNKNOWN_METHOD"),
            device_error("SESSION_TIMEOUT"),
            tapo::Error::Tapo(TapoResponseError::EmptyResult),
            tapo::Error::Tapo(http_error),
            tapo::Error::DeviceNotFound,
        ] {
            assert_eq!(sort_error(&error), ErrorKind::Other, "{error}");
        }
    }

    #[tokio::test]
    async fn network_errors_are_sorted() {
        // Nothing can listen on port 0 of this computer, so this fails without leaving it
        let error = tapo::ApiClient::new("test@example.com", "test password")
            .l930("127.0.0.1:0").await.unwrap_err();
        assert!(matches!(error, tapo::Error::Http(_)), "{error}");
        assert_eq!(sort_error(&error), ErrorKind::Other);
    }

    #[test]
    fn messages_stay_the_same() {
        let error = StripError::with_context("Failed to get device info", device_error("UNKNOWN"));
        assert_eq!(error.message, "Failed to get device info: Device error -1: UNKNOWN");
        assert_eq!(StripError::from(device_error("UNKNOWN")).message, "Device error -1: UNKNOWN");
    }

    #[tokio::test]
    async fn expired_session_is_renewed_once() {
        let strip = TestStrip::new(1, None);
        assert_eq!(strip.call().await, Ok(1));
        assert_eq!(strip.call().await, Ok(1));
        assert_eq!(strip.login_count(), 1);
    }

    #[tokio::test]
    async fn session_that_expires_again_returns_the_error() {
        let strip = TestStrip::new(2, None);
        assert_eq!(strip.call().await, Err(ErrorKind::Expired));
        assert_eq!(strip.login_count(), 1);
    }

    #[tokio::test]
    async fn refused_renewal_is_not_repeated_until_it_is_allowed() {
        let strip = TestStrip::new(1, Some("TPAP_CREDENTIALS"));
        assert_eq!(strip.call().await, Err(ErrorKind::Refused));
        assert!(strip.session.strip_state.login_refused());
        assert_eq!(strip.call().await, Err(ErrorKind::Expired));
        assert_eq!(strip.call().await, Err(ErrorKind::Expired));
        assert_eq!(strip.login_count(), 1);

        strip.session.strip_state.allow_login();
        let used_handle = strip.session.current_handle().await;
        let renewal = strip.session.renew(&used_handle, RenewalReason::RequestedByUser, || strip.log_in()).await;
        assert_eq!(renewal.unwrap_err().kind, ErrorKind::Refused);
        assert_eq!(strip.call().await, Err(ErrorKind::Expired));
        assert_eq!(strip.login_count(), 2);
    }

    #[tokio::test]
    async fn overlapping_calls_share_one_renewal() {
        let strip = TestStrip::new(1, None);
        let results = tokio::join!(strip.call(), strip.call(), strip.call());
        assert_eq!(results, (Ok(1), Ok(1), Ok(1)));
        assert_eq!(strip.login_count(), 1);
    }

    #[tokio::test]
    async fn overlapping_calls_do_not_repeat_a_refused_login() {
        let strip = TestStrip::new(1, Some("HASH_MISMATCH"));
        let (first, second, third) = tokio::join!(strip.call(), strip.call(), strip.call());
        // Which call logs in is up to the runtime, and the others return their own error
        let refused_count = [first, second, third].iter().filter(|result| **result == Err(ErrorKind::Refused)).count();
        assert_eq!(refused_count, 1);
        assert!([first, second, third].iter().all(|result| result.is_err()));
        assert_eq!(strip.login_count(), 1);
    }

    #[tokio::test]
    async fn failed_renewal_waits_before_the_next_one() {
        let strip = TestStrip::new(1, Some("DEVICE_ERROR"));
        assert_eq!(strip.call().await, Err(ErrorKind::Other));
        assert!(!strip.session.strip_state.login_refused());
        assert_eq!(strip.call().await, Err(ErrorKind::Expired));
        assert_eq!(strip.login_count(), 1);
    }

    #[tokio::test]
    async fn other_errors_do_not_log_in() {
        let strip = TestStrip::new(0, None);
        for error_kind in ["UNKNOWN_METHOD", "PARAMS"] {
            let result: Result<(), StripError> = strip.session
                .run(|| strip.log_in(), move |_| async move { Err(device_error(error_kind).into()) }).await;
            assert_eq!(result.unwrap_err().kind, ErrorKind::Other);
        }
        assert_eq!(strip.login_count(), 0);
    }

    #[test]
    fn only_a_changed_status_is_reported() {
        let strip_state = StripStates::default().get("test strip");
        let connected = StripStatus { connected: true, login_refused: false };
        assert!(!strip_state.update_shown_status(StripStatus::default()));
        assert!(strip_state.update_shown_status(connected));
        assert!(!strip_state.update_shown_status(connected));
    }

    #[test]
    fn a_connection_failure_is_logged_once_per_reason_and_again_after_connecting() {
        let strip_state = StripStates::default().get("test strip");

        // The first failure with a reason is logged, repeats of the same reason are not.
        assert!(strip_state.note_connection_failure("timed out"));
        assert!(!strip_state.note_connection_failure("timed out"));
        assert!(!strip_state.note_connection_failure("timed out"));

        // A different reason is logged again.
        assert!(strip_state.note_connection_failure("no route"));

        // Connecting clears the reason, so the next failure is logged, and the return is told once.
        assert!(strip_state.note_connected());
        assert!(!strip_state.note_connected(), "connecting again is not a return");
        assert!(strip_state.note_connection_failure("timed out"));
    }

    #[test]
    fn signing_in_allows_every_login_again() {
        let strip_states = StripStates::default();
        strip_states.get("test strip").note_failed_login(&unauthorized("LOGIN").into());
        assert!(strip_states.get("test strip").login_refused());
        strip_states.allow_all_logins();
        assert!(!strip_states.get("test strip").login_refused());
    }
}
